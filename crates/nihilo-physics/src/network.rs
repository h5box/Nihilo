//! Steady flow through a network of conductances: watts driven by kelvins, or
//! amperes driven by volts.
//!
//! Solved by conjugate gradients on top of a multigrid of ever coarser networks,
//! each made by taking nodes together that are joined well (Notay, "An
//! aggregation-based algebraic multigrid method", ETNA 37, 2010). The effort per
//! node does not grow with the network.

/// Nodes joined by conductances. Some are also joined to the outside, whose
/// potential is given.
#[derive(Clone, Default)]
pub struct Network {
    /// Higher node, lower node, conductance.
    links: Vec<(u32, u32, f64)>,
    /// Conductance to the outside per node, and what flows in: sources, and what
    /// the outside would send into a node of potential 0.
    held: Vec<f64>,
    inflow: Vec<f64>,
}

impl Network {
    pub fn new(nodes: usize) -> Network {
        Network { links: Vec::new(), held: vec![0.0; nodes], inflow: vec![0.0; nodes] }
    }

    pub fn link(&mut self, a: usize, b: usize, conductance: f64) {
        if a != b && conductance > 0.0 {
            self.links.push((a.max(b) as u32, a.min(b) as u32, conductance));
        }
    }

    /// Joins a node to the outside at `potential`.
    pub fn hold(&mut self, node: usize, conductance: f64, potential: f64) {
        self.held[node] += conductance;
        self.inflow[node] += conductance * potential;
    }

    pub fn feed(&mut self, node: usize, flow: f64) {
        self.inflow[node] += flow;
    }

    /// Improves `potential` until the flows that do not add up to zero at their
    /// nodes sum to less than `leak`. Returns the steps this took. Every group of
    /// joined nodes that is fed has to be held somewhere.
    pub fn solve(&self, potential: &mut [f64], leak: f64) -> usize {
        let grids = Grids::new(self);
        let fine = &grids.0[0].matrix;
        let mut flow = fine.times(potential);
        let mut rest: Vec<f64> = self.inflow.iter().zip(&flow).map(|(b, f)| b - f).collect();
        let mut direction: Vec<f64> = Vec::new();
        let mut power = 0.0;
        for step in 0..MOST_STEPS {
            if rest.iter().map(|r| r.abs()).sum::<f64>() <= leak {
                return step;
            }
            let better = grids.improve(0, &rest);
            // Independent of the last step in the sense of the network.
            let keep = if direction.is_empty() { 0.0 } else { -dot(&better, &flow) / power };
            direction.resize(better.len(), 0.0);
            direction.iter_mut().zip(&better).for_each(|(d, b)| *d = b + keep * *d);
            flow = fine.times(&direction);
            power = dot(&direction, &flow);
            if power <= 0.0 {
                return step;
            }
            let length = dot(&direction, &rest) / power;
            add(potential, length, &direction);
            add(&mut rest, -length, &flow);
        }
        MOST_STEPS
    }
}

/// Rounding ends progress long before.
const MOST_STEPS: usize = 300;

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn add(to: &mut [f64], factor: f64, what: &[f64]) {
    to.iter_mut().zip(what).for_each(|(t, w)| *t += factor * w);
}

/// The balance of every node as a symmetric matrix, stored by its lower half.
struct Matrix {
    /// Links of node `i` to earlier nodes are `start[i]..start[i + 1]`.
    start: Vec<u32>,
    links: Vec<(u32, f64)>,
    diagonal: Vec<f64>,
    /// 0 for a node that is joined to nothing.
    inverse: Vec<f64>,
}

impl Matrix {
    fn new(net: &Network) -> Matrix {
        let mut start = vec![0u32; net.held.len() + 1];
        net.links.iter().for_each(|l| start[l.0 as usize + 1] += 1);
        (1..start.len()).for_each(|i| start[i] += start[i - 1]);
        let mut next = start.clone();
        let mut links = vec![(0u32, 0.0); net.links.len()];
        let mut diagonal = net.held.clone();
        for &(high, low, g) in &net.links {
            links[next[high as usize] as usize] = (low, g);
            next[high as usize] += 1;
            diagonal[high as usize] += g;
            diagonal[low as usize] += g;
        }
        let inverse = diagonal.iter().map(|d| if *d > 0.0 { 1.0 / d } else { 0.0 }).collect();
        Matrix { start, links, diagonal, inverse }
    }

    fn earlier(&self, i: usize) -> &[(u32, f64)] {
        &self.links[self.start[i] as usize..self.start[i + 1] as usize]
    }

    /// What flows out of every node at the potentials `x`.
    fn times(&self, x: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; x.len()];
        for i in 0..x.len() {
            let mut sum = self.diagonal[i] * x[i];
            for &(k, g) in self.earlier(i) {
                sum -= g * x[k as usize];
                out[k as usize] -= g * x[i];
            }
            out[i] = sum;
        }
        out
    }

    /// Balances one node after the other, from all potentials 0. Returns the
    /// potentials and what is left to balance.
    fn sweep_up(&self, b: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let (mut x, mut rest) = (vec![0.0; b.len()], vec![0.0; b.len()]);
        for i in 0..b.len() {
            let sum: f64 = self.earlier(i).iter().map(|(k, g)| g * x[*k as usize]).sum();
            x[i] = (b[i] + sum) * self.inverse[i];
            for &(k, g) in self.earlier(i) {
                rest[k as usize] += g * x[i];
            }
        }
        (x, rest)
    }

    /// Balances one node after the other, from the last to the first.
    fn sweep_down(&self, b: &[f64], x: &mut [f64]) {
        let mut inflow = b.to_vec();
        for i in (0..b.len()).rev() {
            let sum: f64 = self.earlier(i).iter().map(|(k, g)| g * x[*k as usize]).sum();
            x[i] = (inflow[i] + sum) * self.inverse[i];
            for &(k, g) in self.earlier(i) {
                inflow[k as usize] += g * x[i];
            }
        }
    }
}

/// A network and the node of the next coarser one that stands for each of its
/// nodes, or [`NONE`] for nodes that a sweep balances by itself.
struct Grid {
    matrix: Matrix,
    coarse: Vec<u32>,
    coarse_nodes: usize,
}

const NONE: u32 = u32::MAX;

struct Grids(Vec<Grid>);

impl Grids {
    fn new(net: &Network) -> Grids {
        let mut grids = Vec::new();
        let mut net = std::borrow::Cow::Borrowed(net);
        loop {
            let nodes = net.held.len();
            let (coarse, count) = pairs(&net);
            let halved = net.merged(&coarse, count);
            let (again, coarse_nodes) = pairs(&halved);
            let coarse: Vec<u32> = coarse.iter().map(|c| again.get(*c as usize).copied().unwrap_or(NONE)).collect();
            let next = halved.merged(&again, coarse_nodes);
            grids.push(Grid { matrix: Matrix::new(&net), coarse, coarse_nodes });
            if coarse_nodes == 0 || coarse_nodes * 10 > nodes * 9 {
                return Grids(grids);
            }
            net = std::borrow::Cow::Owned(next);
        }
    }

    /// Approximately the potentials for the inflows `b`: a sweep, a correction from
    /// the coarser network, and a sweep back.
    fn improve(&self, level: usize, b: &[f64]) -> Vec<f64> {
        let grid = &self.0[level];
        let (mut x, rest) = grid.matrix.sweep_up(b);
        if level + 1 < self.0.len() {
            let mut sums = vec![0.0; grid.coarse_nodes];
            let taken = |c: &&u32| **c != NONE;
            grid.coarse.iter().zip(&rest).filter(|(c, _)| taken(c)).for_each(|(c, r)| sums[*c as usize] += r);
            let coarse = self.two_steps(level + 1, &sums);
            grid.coarse.iter().zip(&mut x).filter(|(c, _)| taken(c)).for_each(|(c, x)| *x += coarse[*c as usize]);
        }
        grid.matrix.sweep_down(b, &mut x);
        x
    }

    /// The best that two improvements can be put together to. Nodes of one
    /// potential are a crude picture of a smooth field; without this, the picture
    /// would get worse from level to level.
    fn two_steps(&self, level: usize, b: &[f64]) -> Vec<f64> {
        let matrix = &self.0[level].matrix;
        let mut first = self.improve(level, b);
        let flow = matrix.times(&first);
        let power = dot(&first, &flow);
        if power <= 0.0 {
            return first;
        }
        let length = dot(&first, b) / power;
        let mut rest = b.to_vec();
        add(&mut rest, -length, &flow);
        first.iter_mut().for_each(|x| *x *= length);
        if dot(&rest, &rest) < 0.0625 * dot(b, b) {
            return first;
        }
        let mut second = self.improve(level, &rest);
        // Independent of the first in the sense of the network.
        let shared = dot(&second, &flow) / (power * length);
        add(&mut second, -shared, &first);
        let own = matrix.times(&second);
        let own_power = dot(&second, &own);
        if own_power > 0.0 {
            add(&mut first, dot(&second, &rest) / own_power, &second);
        }
        first
    }
}

impl Network {
    /// The network with every group of nodes made one. Links within a group vanish.
    fn merged(&self, group: &[u32], count: usize) -> Network {
        let mut out = Network::new(count);
        for (g, held) in group.iter().zip(&self.held).filter(|(g, _)| **g != NONE) {
            out.held[*g as usize] += held;
        }
        let mut links: Vec<(u32, u32, f64)> = Vec::with_capacity(self.links.len());
        for &(a, b, g) in &self.links {
            let (a, b) = (group[a as usize], group[b as usize]);
            if a == NONE || b == NONE {
                // What a node left out would pass on is counted as held.
                [a, b].into_iter().filter(|x| *x != NONE).for_each(|x| out.held[x as usize] += g);
            } else if a != b {
                links.push((a.max(b), a.min(b), g));
            }
        }
        links.sort_unstable_by_key(|l| (l.0, l.1));
        for (a, b, g) in links {
            match out.links.last_mut() {
                Some(last) if (last.0, last.1) == (a, b) => last.2 += g,
                _ => out.links.push((a, b, g)),
            }
        }
        out
    }
}

/// Pairs every node with the free neighbour that it is joined to best. Nodes that
/// are held much better than they are joined need no coarser network.
fn pairs(net: &Network) -> (Vec<u32>, usize) {
    let n = net.held.len();
    let mut start = vec![0u32; n + 1];
    net.links.iter().flat_map(|l| [l.0, l.1]).for_each(|i| start[i as usize + 1] += 1);
    (0..n).for_each(|i| start[i + 1] += start[i]);
    let mut next = start.clone();
    let mut around = vec![(0u32, 0.0); 2 * net.links.len()];
    let mut joined = vec![0.0; n];
    for &(a, b, g) in &net.links {
        for (from, to) in [(a, b), (b, a)] {
            around[next[from as usize] as usize] = (to, g);
            next[from as usize] += 1;
            joined[from as usize] += g;
        }
    }
    const FREE: u32 = u32::MAX - 1;
    let mut group = vec![FREE; n];
    let mut count = 0;
    for i in 0..n {
        if group[i] == FREE && net.held[i] >= 5.0 * joined[i] {
            group[i] = NONE;
        }
    }
    for i in 0..n {
        if group[i] != FREE {
            continue;
        }
        let links = &around[start[i] as usize..start[i + 1] as usize];
        let best = links.iter().map(|l| l.1).fold(0.0, f64::max);
        let mut partner: Option<(u32, f64)> = None;
        for &(k, g) in links.iter().filter(|(k, g)| group[*k as usize] == FREE && *g >= 0.25 * best) {
            if partner.is_none_or(|(_, p)| g > p) {
                partner = Some((k, g));
            }
        }
        group[i] = count;
        if let Some((k, _)) = partner {
            group[k as usize] = count;
        }
        count += 1;
    }
    (group, count as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A strip of unit links, fed at its first node, held at its last.
    #[test]
    fn a_chain_adds_up() {
        let mut net = Network::new(50);
        (1..50).for_each(|i| net.link(i - 1, i, 2.0));
        net.feed(0, 3.0);
        net.hold(49, 4.0, 10.0);
        let mut u = vec![0.0; 50];
        net.solve(&mut u, 1e-12);
        for (i, u) in u.iter().enumerate() {
            let exact = 10.0 + 3.0 / 4.0 + (49 - i) as f64 * 3.0 / 2.0;
            assert!((u - exact).abs() < 1e-9, "{i}: {u} {exact}");
        }
    }

    /// Groups of nodes without a source and without a hold keep their potential.
    #[test]
    fn loose_groups_stay() {
        let mut net = Network::new(6);
        net.link(0, 1, 1.0);
        net.link(1, 2, 1.0);
        net.hold(0, 1.0, 5.0);
        net.link(3, 4, 1.0);
        let mut u = vec![0.0; 6];
        net.solve(&mut u, 1e-12);
        assert!(u[..3].iter().all(|u| (u - 5.0).abs() < 1e-9) && u[3..] == [0.0; 3], "{u:?}");
    }

    /// The number of steps hardly grows with the grid, also with sheets that
    /// conduct very differently.
    #[test]
    fn large_grids_take_few_steps() {
        let steps = |n: usize| {
            let mut net = Network::new(2 * n * n);
            for (layer, g) in [(0, 1.0), (1, 0.02)] {
                for i in 0..n * n {
                    let node = layer * n * n + i;
                    if i % n > 0 {
                        net.link(node - 1, node, g);
                    }
                    if i >= n {
                        net.link(node - n, node, g);
                    }
                    if layer == 1 {
                        net.link(i, node, 0.01);
                    }
                    net.hold(node, 1.0 / (n * n) as f64, 0.0);
                }
            }
            net.feed(n * n / 2 + n / 2, 1.0);
            let mut u = vec![0.0; 2 * n * n];
            let clock = std::time::Instant::now();
            let steps = net.solve(&mut u, 1e-9);
            println!("{n}: {steps} {:?}", clock.elapsed());
            let lost: f64 = u.iter().map(|u| u / (n * n) as f64).sum();
            assert!((lost - 1.0).abs() < 1e-8, "{lost}");
            steps
        };
        let (small, large) = (steps(40), steps(160));
        steps(320);
        assert!(large < 30 && large < 2 * small, "{small} {large}");
    }
}
