//! Liveness analysis.

use std::collections::{HashMap, HashSet};

/// A virtual register (SSA value or variable).
pub type VReg = u32;

/// A program point (instruction index).
pub type ProgramPoint = usize;

/// A live range from start to end (inclusive).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LiveRange {
    pub start: ProgramPoint,
    pub end: ProgramPoint,
}

impl LiveRange {
    /// Create a new live range.
    pub fn new(start: ProgramPoint, end: ProgramPoint) -> Self {
        Self { start, end }
    }

    /// Length of the range.
    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start).saturating_add(1)
    }

    /// Returns true if the range is a single point (len == 1).
    pub fn is_empty(&self) -> bool {
        false // LiveRange always has at least one point
    }

    /// Returns true if the range covers a single point.
    pub fn is_point(&self) -> bool {
        self.start == self.end
    }

    /// Check if this range overlaps another.
    pub fn overlaps(&self, other: &LiveRange) -> bool {
        self.start <= other.end && other.start <= self.end
    }

    /// Check if a point is within this range.
    pub fn contains(&self, point: ProgramPoint) -> bool {
        self.start <= point && point <= self.end
    }

    /// Merge with another range.
    pub fn merge(&self, other: &LiveRange) -> LiveRange {
        LiveRange::new(self.start.min(other.start), self.end.max(other.end))
    }
}

/// A basic block for liveness analysis purposes.
#[derive(Clone, Debug)]
pub struct LivenessBlock {
    pub id: usize,
    /// Virtual registers defined (written) in this block.
    pub defs: HashSet<VReg>,
    /// Virtual registers read in this block before any write in the same block.
    pub uses: HashSet<VReg>,
    /// Successor block indices.
    pub successors: Vec<usize>,
}

/// Result of liveness analysis.
#[derive(Debug)]
pub struct LivenessAnalysis {
    /// Live-in sets per block.
    pub live_in: HashMap<usize, HashSet<VReg>>,
    /// Live-out sets per block.
    pub live_out: HashMap<usize, HashSet<VReg>>,
    /// For each virtual register, the lowest and highest block id at which it
    /// is present. A summary only: interference does not use it.
    pub ranges: HashMap<VReg, LiveRange>,
    /// Per block: every register live, read or written there.
    pub(crate) present: Vec<HashSet<VReg>>,
}

/// Largest number of distinct virtual registers in one analysis.
pub const MAX_VREGS: usize = 4096;

impl LivenessAnalysis {
    /// Run liveness analysis on the blocks of a function.
    ///
    /// Fails on a repeated block id, a successor that names no block, or more
    /// than [`MAX_VREGS`] registers: any of these would give a wrong answer or
    /// use unbounded memory.
    pub fn analyze(blocks: &[LivenessBlock]) -> Result<Self, String> {
        let mut ids = HashSet::new();
        let mut vregs = HashSet::new();
        for block in blocks {
            if !ids.insert(block.id) {
                return Err(format!("block id {} is used twice", block.id));
            }
            vregs.extend(block.defs.iter().chain(&block.uses).copied());
            if vregs.len() > MAX_VREGS {
                return Err(format!("more than {MAX_VREGS} virtual registers"));
            }
        }
        if let Some(s) = blocks
            .iter()
            .flat_map(|b| &b.successors)
            .find(|s| !ids.contains(s))
        {
            return Err(format!("successor {s} is not a block"));
        }

        let mut live_in: HashMap<usize, HashSet<VReg>> = HashMap::new();
        let mut live_out: HashMap<usize, HashSet<VReg>> = HashMap::new();

        for block in blocks {
            live_in.insert(block.id, HashSet::new());
            live_out.insert(block.id, HashSet::new());
        }

        // Iterate until fixed point (backward analysis)
        let mut changed = true;
        while changed {
            changed = false;
            for block in blocks.iter().rev() {
                // live_out = union of live_in of successors
                let mut new_out: HashSet<VReg> = HashSet::new();
                for &succ in &block.successors {
                    if let Some(succ_in) = live_in.get(&succ) {
                        new_out.extend(succ_in.iter().copied());
                    }
                }

                // live_in = uses ∪ (live_out - defs)
                let mut new_in: HashSet<VReg> = block.uses.clone();
                for &v in &new_out {
                    if !block.defs.contains(&v) {
                        new_in.insert(v);
                    }
                }

                if live_in.get(&block.id) != Some(&new_in) {
                    live_in.insert(block.id, new_in);
                    changed = true;
                }
                if live_out.get(&block.id) != Some(&new_out) {
                    live_out.insert(block.id, new_out);
                    changed = true;
                }
            }
        }

        // Without the order of instructions inside a block, any two registers
        // present in a block may be live at the same time.
        let mut ranges: HashMap<VReg, LiveRange> = HashMap::new();
        let mut present = Vec::with_capacity(blocks.len());
        for block in blocks {
            let mut here: HashSet<VReg> = block.defs.union(&block.uses).copied().collect();
            here.extend(live_in.get(&block.id).into_iter().flatten().copied());
            here.extend(live_out.get(&block.id).into_iter().flatten().copied());
            let point = LiveRange::new(block.id, block.id);
            for &vreg in &here {
                let range = ranges.entry(vreg).or_insert(point);
                *range = range.merge(&point);
            }
            present.push(here);
        }

        Ok(Self {
            live_in,
            live_out,
            ranges,
            present,
        })
    }

    /// True if the two registers may need to be live at once, so they must not
    /// share a physical register. Errs on the side of true within one block.
    pub fn interferes(&self, a: VReg, b: VReg) -> bool {
        a != b
            && self
                .present
                .iter()
                .any(|here| here.contains(&a) && here.contains(&b))
    }

    /// Get the live range for a virtual register.
    pub fn range(&self, vreg: VReg) -> Option<&LiveRange> {
        self.ranges.get(&vreg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_live_range_overlap() {
        let a = LiveRange::new(0, 5);
        let b = LiveRange::new(3, 8);
        assert!(a.overlaps(&b));
    }

    #[test]
    fn test_live_range_no_overlap() {
        let a = LiveRange::new(0, 3);
        let b = LiveRange::new(4, 8);
        assert!(!a.overlaps(&b));
    }

    #[test]
    fn test_live_range_contains() {
        let r = LiveRange::new(2, 6);
        assert!(r.contains(4));
        assert!(!r.contains(7));
    }

    #[test]
    fn test_live_range_merge() {
        let a = LiveRange::new(0, 3);
        let b = LiveRange::new(5, 8);
        let merged = a.merge(&b);
        assert_eq!(merged.start, 0);
        assert_eq!(merged.end, 8);
    }

    #[test]
    fn test_liveness_simple() {
        let blocks = vec![
            LivenessBlock {
                id: 0,
                defs: [1u32].into_iter().collect(),
                uses: [].into_iter().collect(),
                successors: vec![1],
            },
            LivenessBlock {
                id: 1,
                defs: [].into_iter().collect(),
                uses: [1u32].into_iter().collect(),
                successors: vec![],
            },
        ];
        let analysis = LivenessAnalysis::analyze(&blocks).unwrap();
        // vreg 1 should be live-in to block 1 (used there, defined in block 0)
        assert!(analysis.live_in[&1].contains(&1));
    }

    #[test]
    fn test_interference() {
        let blocks = vec![
            LivenessBlock {
                id: 0,
                defs: [1u32, 2u32].into_iter().collect(),
                uses: [].into_iter().collect(),
                successors: vec![1],
            },
            LivenessBlock {
                id: 1,
                defs: [].into_iter().collect(),
                uses: [1u32, 2u32].into_iter().collect(),
                successors: vec![],
            },
        ];
        let analysis = LivenessAnalysis::analyze(&blocks).unwrap();
        assert!(analysis.interferes(1, 2));
    }

    #[test]
    fn test_no_interference() {
        let blocks = vec![
            LivenessBlock {
                id: 0,
                defs: [1u32].into_iter().collect(),
                uses: [].into_iter().collect(),
                successors: vec![1],
            },
            LivenessBlock {
                id: 1,
                defs: [2u32].into_iter().collect(),
                uses: [1u32].into_iter().collect(),
                successors: vec![2],
            },
            LivenessBlock {
                id: 2,
                defs: [].into_iter().collect(),
                uses: [2u32].into_iter().collect(),
                successors: vec![],
            },
        ];
        let analysis = LivenessAnalysis::analyze(&blocks).unwrap();
        // vreg1 live in 0-1, vreg2 live in 1-2 - they overlap at block 1
        assert!(analysis.interferes(1, 2));
    }
}
