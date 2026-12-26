use reg_alloc::{coloring::*, interference::*, liveness::*, register::*, spill::*};
use std::collections::HashSet;

fn block(id: usize, defs: &[u32], uses: &[u32], successors: &[usize]) -> LivenessBlock {
    LivenessBlock {
        id,
        defs: defs.iter().copied().collect::<HashSet<_>>(),
        uses: uses.iter().copied().collect(),
        successors: successors.to_vec(),
    }
}

#[test]
fn values_live_around_a_loop_get_different_registers() {
    // 1 is read at the loop head, so it is live through the body where 2 is.
    let blocks = [
        block(0, &[1], &[], &[1]),
        block(1, &[], &[1], &[2]),
        block(2, &[2], &[2], &[1]),
    ];
    let a = LivenessAnalysis::analyze(&blocks).unwrap();
    assert!(a.interferes(1, 2));
    let got = GraphColoring::new(2, RegisterClass::Integer)
        .allocate(&InterferenceGraph::from_liveness(&a));
    assert_ne!(got.mapping[&1], got.mapping[&2]);
}

#[test]
fn many_registers_do_not_wrap_to_none() {
    let mut g = InterferenceGraph::new();
    g.add_edge(1, 2);
    let got = GraphColoring::new(256, RegisterClass::Integer).allocate(&g);
    assert!(got.spilled.is_empty());
}

#[test]
fn a_register_file_limits_the_registers_used() {
    let mut g = InterferenceGraph::new();
    g.add_edge(1, 2);
    let mut file = RegisterFile::new_int(1);
    let got = GraphColoring::new(8, RegisterClass::Integer).allocate_with_file(&g, &mut file);
    assert_eq!((got.mapping.len(), got.spilled.len()), (1, 1));
}

#[test]
fn spilling_does_not_invent_code() {
    let mut s = SpillManager::new(8);
    s.spill_vregs(&[1, 2]);
    assert_eq!((s.slot_count(), s.instruction_count()), (2, 0));
}

#[test]
fn random_control_flow_never_shares_a_register_between_live_values() {
    let mut s = 9u64;
    let mut r = move |n: u64| {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (s >> 33) % n
    };
    for _ in 0..2000 {
        let n = 1 + r(5) as usize;
        let blocks: Vec<_> = (0..n)
            .map(|id| {
                let mut pick = |k: u64| (0..6u32).filter(|_| r(k) == 0).collect::<Vec<_>>();
                let (d, u) = (pick(4), pick(5));
                let succ: Vec<usize> = (0..n).filter(|_| r(3) == 0).collect();
                block(id, &d, &u, &succ)
            })
            .collect();
        let a = LivenessAnalysis::analyze(&blocks).unwrap();
        // Slow method: v is live on entry to b if some path from b reads it
        // before any write.
        let live = |b: usize, v: u32| {
            let (mut todo, mut seen) = (vec![b], HashSet::new());
            while let Some(x) = todo.pop() {
                if !seen.insert(x) {
                    continue;
                }
                if blocks[x].uses.contains(&v) {
                    return true;
                }
                if !blocks[x].defs.contains(&v) {
                    todo.extend(&blocks[x].successors);
                }
            }
            false
        };
        let got = GraphColoring::new(3, RegisterClass::Integer)
            .allocate(&InterferenceGraph::from_liveness(&a));
        for b in 0..n {
            for v in 0..6 {
                assert_eq!(a.live_in[&b].contains(&v), live(b, v));
                for w in 0..v {
                    let both_in = live(b, v) && live(b, w);
                    // A value written here must not take a live-out register.
                    let out = |x| blocks[b].successors.iter().any(|&s| live(s, x));
                    let at_write = (blocks[b].defs.contains(&v) && out(w))
                        || (blocks[b].defs.contains(&w) && out(v));
                    if both_in || at_write {
                        assert!(a.interferes(v, w), "{blocks:?} {v} {w}");
                        if let (Some(x), Some(y)) = (got.mapping.get(&v), got.mapping.get(&w)) {
                            assert_ne!(x, y);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_broken_graph_of_blocks_is_an_error() {
    assert!(LivenessAnalysis::analyze(&[block(0, &[], &[], &[7])]).is_err());
    assert!(
        LivenessAnalysis::analyze(&[block(0, &[], &[], &[]), block(0, &[], &[], &[])]).is_err()
    );
}
