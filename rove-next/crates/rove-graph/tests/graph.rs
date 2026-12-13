use rove_graph::{compile, Edge, GraphError};

fn edge(from: usize, to: usize, delayed: bool) -> Edge {
    Edge { from, to, delayed }
}

#[test]
fn cycles_require_explicit_delay() {
    assert_eq!(
        compile(2, &[edge(0, 1, false), edge(1, 0, false)]),
        Err(GraphError::UndelayedCycle)
    );
    let schedule = compile(2, &[edge(0, 1, false), edge(1, 0, true)]).expect("delayed");
    assert_eq!(schedule.order, [0, 1]);
    assert_eq!(schedule.feedback, [edge(1, 0, true)]);
    assert_eq!(
        compile(1, &[edge(0, 0, false)]),
        Err(GraphError::UndelayedCycle)
    );
}

#[test]
fn invalid_and_duplicate_edges_are_rejected() {
    assert_eq!(
        compile(1, &[edge(0, 2, false)]),
        Err(GraphError::UnknownNode)
    );
    assert_eq!(
        compile(2, &[edge(0, 1, false), edge(0, 1, true)]),
        Err(GraphError::DuplicateEdge)
    );
}

#[test]
fn generated_graphs_respect_every_instantaneous_dependency() {
    let mut seed = 42u32;
    for _ in 0..2048 {
        let mut edges = Vec::new();
        for a in 0..8 {
            for b in 0..8 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                if seed >> 29 == 0 {
                    edges.push(edge(a, b, a >= b));
                }
            }
        }
        let schedule = compile(8, &edges).expect("acyclic instantaneous edges");
        for e in edges.iter().filter(|e| !e.delayed) {
            let a = schedule
                .order
                .iter()
                .position(|v| *v == e.from)
                .expect("node");
            let b = schedule
                .order
                .iter()
                .position(|v| *v == e.to)
                .expect("node");
            assert!(a < b);
        }
        edges.reverse();
        assert_eq!(compile(8, &edges).expect("same graph"), schedule);
    }
}
