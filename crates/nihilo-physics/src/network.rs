//! Steady flow through a network of conductances: watts driven by kelvins, or
//! amperes driven by volts.

/// Nodes joined by conductances. Some are also joined to the outside, whose
/// potential is given.
#[derive(Clone, Default)]
pub struct Network {
    links: Vec<(u32, u32, f64)>,
    /// Conductance to the outside per node, and what flows in: sources, and what
    /// the outside would send into a node held at potential 0.
    held: Vec<f64>,
    inflow: Vec<f64>,
}

impl Network {
    pub fn new(nodes: usize) -> Network {
        Network { links: Vec::new(), held: vec![0.0; nodes], inflow: vec![0.0; nodes] }
    }

    pub fn nodes(&self) -> usize {
        self.held.len()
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
        let m = Matrix::new(self);
        let n = self.nodes();
        let mut rest = vec![0.0; n];
        m.multiply(potential, &mut rest);
        rest.iter_mut().zip(&self.inflow).for_each(|(r, b)| *r = b - *r);
        let mut better = vec![0.0; n];
        m.approximate(&rest, &mut better);
        let mut direction = better.clone();
        let mut flow = vec![0.0; n];
        let mut gain = dot(&rest, &better);
        // Rounding ends progress long before this many steps.
        let limit = 200 + 20 * (n as f64).sqrt() as usize;
        for step in 0..limit {
            if rest.iter().map(|r| r.abs()).sum::<f64>() <= leak || gain <= 0.0 {
                return step;
            }
            m.multiply(&direction, &mut flow);
            let length = gain / dot(&direction, &flow);
            for i in 0..n {
                potential[i] += length * direction[i];
                rest[i] -= length * flow[i];
            }
            m.approximate(&rest, &mut better);
            let next = dot(&rest, &better);
            let keep = next / gain;
            gain = next;
            direction.iter_mut().zip(&better).for_each(|(d, b)| *d = b + keep * *d);
        }
        limit
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// The balance of every node as a symmetric matrix, stored by its lower half, and
/// an incomplete Cholesky factorisation of it.
struct Matrix {
    /// Links of node `i` to earlier nodes are `start[i]..start[i + 1]`.
    start: Vec<u32>,
    other: Vec<u32>,
    conductance: Vec<f64>,
    diagonal: Vec<f64>,
    /// Inverse diagonal of the factorisation; its other entries are the links.
    pivot: Vec<f64>,
}

/// Share of the dropped fill that is taken off the diagonal instead
/// (Gustafsson's modification). At 1, smooth errors vanish fastest but single
/// bad nodes slow the iteration down.
const KEPT_FILL: f64 = 0.98;

impl Matrix {
    fn new(net: &Network) -> Matrix {
        let n = net.nodes();
        let mut start = vec![0u32; n + 1];
        for &(high, ..) in &net.links {
            start[high as usize + 1] += 1;
        }
        for i in 0..n {
            start[i + 1] += start[i];
        }
        let mut next = start.clone();
        let mut other = vec![0u32; net.links.len()];
        let mut conductance = vec![0.0; net.links.len()];
        let mut diagonal = net.held.clone();
        let mut later = vec![0.0; n];
        for &(high, low, g) in &net.links {
            let at = &mut next[high as usize];
            other[*at as usize] = low;
            conductance[*at as usize] = g;
            *at += 1;
            diagonal[high as usize] += g;
            diagonal[low as usize] += g;
            later[low as usize] += g;
        }
        let mut pivot = vec![0.0; n];
        for i in 0..n {
            let mut d = diagonal[i];
            for at in start[i] as usize..start[i + 1] as usize {
                let (k, g) = (other[at] as usize, conductance[at]);
                d -= g * pivot[k] * (g + KEPT_FILL * (later[k] - g));
            }
            // Only the last node of a group that is held nowhere has nothing left.
            pivot[i] = match diagonal[i] {
                0.0 => 0.0,
                full if d <= 1e-12 * full => 1.0 / full,
                _ => 1.0 / d,
            };
        }
        Matrix { start, other, conductance, diagonal, pivot }
    }

    fn earlier(&self, i: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        let range = self.start[i] as usize..self.start[i + 1] as usize;
        self.other[range.clone()].iter().zip(&self.conductance[range]).map(|(&k, &g)| (k as usize, g))
    }

    fn multiply(&self, x: &[f64], out: &mut [f64]) {
        for i in 0..x.len() {
            let mut sum = self.diagonal[i] * x[i];
            for (k, g) in self.earlier(i) {
                sum -= g * x[k];
                out[k] -= g * x[i];
            }
            out[i] = sum;
        }
    }

    /// Solves with the factorisation instead of the matrix.
    fn approximate(&self, b: &[f64], x: &mut [f64]) {
        let n = b.len();
        for i in 0..n {
            let sum: f64 = self.earlier(i).map(|(k, g)| g * x[k]).sum();
            x[i] = (b[i] + sum) * self.pivot[i];
        }
        for i in (0..n).rev() {
            let xi = x[i];
            for (k, g) in self.earlier(i) {
                x[k] += g * xi * self.pivot[k];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A strip of unit links, 1 fed into its first node, held at its last.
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

    /// The number of steps grows slower than the length of the grid, also with
    /// sheets that conduct very differently.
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
            let steps = net.solve(&mut u, 1e-9);
            let lost: f64 = u.iter().map(|u| u / (n * n) as f64).sum();
            assert!((lost - 1.0).abs() < 1e-8, "{lost}");
            steps
        };
        let (small, large) = (steps(40), steps(160));
        assert!(large < 130 && large < 3 * small, "{small} {large}");
    }
}
