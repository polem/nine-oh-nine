pub type Vector<const N: usize> = [f64; N];
pub type Matrix<const N: usize, const M: usize> = [[f64; M]; N];

/// Trapezoidal discretisation of x' = A x + B u.
pub struct Trapezoid<const N: usize, const M: usize> {
    state_step: Matrix<N, N>,
    input_step: Matrix<N, M>,
    last_input: Vector<M>,
    pub state: Vector<N>,
}

impl<const N: usize, const M: usize> Trapezoid<N, M> {
    pub fn new(a: &Matrix<N, N>, b: &Matrix<N, M>, h: f64) -> Self {
        let mut implicit = [[0.0; N]; N];
        let mut explicit = [[0.0; N]; N];
        for i in 0..N {
            for j in 0..N {
                let identity = if i == j { 1.0 } else { 0.0 };
                implicit[i][j] = identity - a[i][j] * h / 2.0;
                explicit[i][j] = identity + a[i][j] * h / 2.0;
            }
        }
        let inverse = invert(implicit);
        let mut half_b = [[0.0; M]; N];
        for i in 0..N {
            for k in 0..M {
                half_b[i][k] = b[i][k] * h / 2.0;
            }
        }
        Self {
            state_step: multiply(&inverse, &explicit),
            input_step: multiply(&inverse, &half_b),
            last_input: [0.0; M],
            state: [0.0; N],
        }
    }

    /// Swaps in new A and B, keeping the current state.
    pub fn rediscretise(&mut self, a: &Matrix<N, N>, b: &Matrix<N, M>, h: f64) {
        let fresh = Self::new(a, b, h);
        self.state_step = fresh.state_step;
        self.input_step = fresh.input_step;
    }

    pub fn step(&mut self, input: Vector<M>) {
        let mut next = [0.0; N];
        for i in 0..N {
            next[i] = (0..N).map(|j| self.state_step[i][j] * self.state[j]).sum::<f64>()
                + (0..M)
                    .map(|k| self.input_step[i][k] * (input[k] + self.last_input[k]))
                    .sum::<f64>();
        }
        self.state = next;
        self.last_input = input;
    }
}

fn multiply<const N: usize, const K: usize, const M: usize>(
    a: &Matrix<N, K>,
    b: &Matrix<K, M>,
) -> Matrix<N, M> {
    let mut out = [[0.0; M]; N];
    for i in 0..N {
        for j in 0..M {
            out[i][j] = (0..K).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

fn invert<const N: usize>(mut a: Matrix<N, N>) -> Matrix<N, N> {
    let mut inv = [[0.0; N]; N];
    for (i, row) in inv.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for col in 0..N {
        let pivot = (col..N)
            .max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))
            .unwrap();
        a.swap(col, pivot);
        inv.swap(col, pivot);
        let p = a[col][col];
        for j in 0..N {
            a[col][j] /= p;
            inv[col][j] /= p;
        }
        for row in 0..N {
            if row != col {
                let f = a[row][col];
                for j in 0..N {
                    a[row][j] -= f * a[col][j];
                    inv[row][j] -= f * inv[col][j];
                }
            }
        }
    }
    inv
}
