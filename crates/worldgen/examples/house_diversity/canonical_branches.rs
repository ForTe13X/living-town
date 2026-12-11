//! Prove equivalent individualizations by matching components attached to fixed vertices.

use super::Graph;
use std::collections::BTreeMap;

pub(super) struct Branches {
    component: Vec<usize>,
    members: Vec<Vec<usize>>,
    boundary: Vec<Vec<(usize, u8)>>,
}

impl Branches {
    pub(super) fn new(
        colors: &[usize],
        groups: &BTreeMap<usize, Vec<usize>>,
        neighbors: &[Vec<(usize, u8)>],
    ) -> Self {
        // Each singleton color is fixed under any color-preserving automorphism.
        let fixed = colors
            .iter()
            .map(|c| groups[c].len() == 1)
            .collect::<Vec<_>>();
        let boundary = neighbors
            .iter()
            .map(|row| row.iter().copied().filter(|&(j, _)| fixed[j]).collect())
            .collect();
        let mut component = vec![usize::MAX; colors.len()];
        let mut members = Vec::new();
        for i in 0..colors.len() {
            if fixed[i] || component[i] != usize::MAX {
                continue;
            }
            let number = members.len();
            let mut group = vec![i];
            component[i] = number;
            let mut next = 0;
            while next < group.len() {
                for &(j, _) in &neighbors[group[next]] {
                    if !fixed[j] && component[j] == usize::MAX {
                        group.push(j);
                        component[j] = number;
                    }
                }
                next += 1;
            }
            members.push(group);
        }
        Self {
            component,
            members,
            boundary,
        }
    }

    pub(super) fn can_exchange(&self, graph: &Graph, colors: &[usize], a: usize, b: usize) -> bool {
        let left = &self.members[self.component[a]];
        let right = &self.members[self.component[b]];
        if left.len() != right.len() || left.len() > 96 {
            return false;
        }
        let mut candidates = Vec::new();
        for &u in left {
            let matches = right
                .iter()
                .copied()
                .filter(|&v| {
                    (u == a) == (v == b)
                        && colors[u] == colors[v]
                        && graph.nodes[u] == graph.nodes[v]
                        && graph.edges[u][u] == graph.edges[v][v]
                        && self.boundary[u] == self.boundary[v]
                })
                .collect::<Vec<_>>();
            if matches.is_empty() {
                return false;
            }
            candidates.push((u, matches));
        }
        candidates.sort_by_key(|(u, candidates)| (candidates.len(), *u != a));
        // A full bijection preserves the tag (also absence) on every internal
        // edge and the incidence to every fixed boundary vertex. Distinct
        // components can therefore be swapped using the bijection and its
        // inverse; inside one component it is already an automorphism.
        // An inconclusive large or expensive match retains the original search.
        let mut budget = 512;
        extend(graph, &candidates, &mut Vec::new(), &mut budget)
    }
}

fn extend(
    graph: &Graph,
    candidates: &[(usize, Vec<usize>)],
    assigned: &mut Vec<(usize, usize)>,
    budget: &mut usize,
) -> bool {
    let Some((u, choices)) = candidates.get(assigned.len()) else {
        return true;
    };
    for &v in choices {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        if assigned
            .iter()
            .any(|&(p, q)| q == v || graph.edges[*u][p] != graph.edges[v][q])
        {
            continue;
        }
        assigned.push((*u, v));
        if extend(graph, candidates, assigned, budget) {
            return true;
        }
        assigned.pop();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{DOOR_EDGE, Node, OPEN_EDGE, STAIR_EDGE, rank};

    fn graph(n: usize) -> Graph {
        Graph {
            nodes: vec![Node { level: 0, tag: 0 }; n],
            edges: vec![vec![0; n]; n],
        }
    }

    // Small exact reference. Preserve the historical dense neighborhood refinement,
    // visit *every* individualization (even twins), then take the least byte string.
    fn dense_reference(g: &Graph, mut colors: Vec<usize>) -> Vec<u8> {
        loop {
            let keys = g
                .edges
                .iter()
                .enumerate()
                .map(|(i, row)| {
                    let mut adjacent = row
                        .iter()
                        .enumerate()
                        .filter_map(|(j, &e)| (e != 0).then_some((colors[j], e)))
                        .collect::<Vec<_>>();
                    adjacent.sort_unstable();
                    (colors[i], adjacent)
                })
                .collect::<Vec<_>>();
            let refined = rank(&keys);
            if refined == colors {
                break;
            }
            colors = refined;
        }
        let mut groups = BTreeMap::<usize, Vec<usize>>::new();
        for (i, &c) in colors.iter().enumerate() {
            groups.entry(c).or_default().push(i);
        }
        if let Some(tie) = groups
            .values()
            .filter(|v| v.len() > 1)
            .min_by_key(|v| v.len())
        {
            return tie
                .iter()
                .map(|&i| {
                    let mut split = colors.clone();
                    split[i] = groups.len();
                    dense_reference(g, split)
                })
                .min()
                .unwrap();
        }
        let order = groups.values().map(|v| v[0]).collect::<Vec<_>>();
        let mut result = (g.nodes.len() as u32).to_le_bytes().to_vec();
        for &i in &order {
            result.extend([g.nodes[i].level as u8, g.nodes[i].tag]);
            result.extend(order.iter().map(|&j| g.edges[i][j]));
        }
        result
    }

    #[test]
    fn every_five_vertex_graph_keeps_its_dense_canonical_bytes() {
        for mask in 0..(1 << 10) {
            for typed in [false, true] {
                let mut g = graph(5);
                let mut index = 0;
                for i in 0..5 {
                    if typed {
                        g.nodes[i].tag = (i % 2) as u8;
                        g.nodes[i].level = (i / 4) as i8;
                    }
                    for j in 0..i {
                        if mask & (1 << index) != 0 {
                            let edge = if typed {
                                [DOOR_EDGE, OPEN_EDGE, STAIR_EDGE, DOOR_EDGE | OPEN_EDGE]
                                    [(i + j) % 4]
                            } else {
                                OPEN_EDGE
                            };
                            g.connect(i, j, edge);
                        }
                        index += 1;
                    }
                }
                assert_eq!(
                    g.canonical_code(),
                    dense_reference(&g, rank(&g.nodes)),
                    "mask {mask}, typed {typed}"
                );
            }
        }
    }

    #[test]
    fn interchangeable_suites_preserve_boundary_edges_and_node_labels() {
        let mut g = graph(13);
        g.nodes[0].level = 1;
        for i in 0..4 {
            let door = 1 + i * 3;
            g.nodes[door].tag = 32;
            g.nodes[door + 1].tag = 5;
            g.nodes[door + 2].tag = 3;
            g.connect(0, door, DOOR_EDGE);
            g.connect(door, door + 1, OPEN_EDGE);
            g.connect(door + 1, door + 2, DOOR_EDGE);
        }
        assert_eq!(g.canonical_code(), dense_reference(&g, rank(&g.nodes)));
        let original = g.canonical_code();
        g.connect(0, 1, STAIR_EDGE);
        assert_ne!(g.canonical_code(), original);
        assert_eq!(g.canonical_code(), dense_reference(&g, rank(&g.nodes)));
    }

    #[test]
    fn equal_degrees_do_not_prove_a_branch_exchange() {
        // A triangular prism and K3,3 have six equal-degree vertices each.
        let mut g = graph(12);
        for i in 0..3 {
            g.connect(i, (i + 1) % 3, OPEN_EDGE);
            g.connect(3 + i, 3 + (i + 1) % 3, OPEN_EDGE);
            g.connect(i, 3 + i, OPEN_EDGE);
            for j in 0..3 {
                g.connect(i + 6, j + 9, OPEN_EDGE);
            }
        }
        let colors = vec![0; 12];
        let neighbors = g
            .edges
            .iter()
            .map(|row| {
                row.iter()
                    .copied()
                    .enumerate()
                    .filter(|(_, tag)| *tag != 0)
                    .collect()
            })
            .collect::<Vec<_>>();
        let branches = Branches::new(
            &colors,
            &BTreeMap::from([(0, (0..12).collect())]),
            &neighbors,
        );
        assert!(!branches.can_exchange(&g, &colors, 0, 6));
        assert!(branches.can_exchange(&g, &colors, 0, 3));
    }
}
