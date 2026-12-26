//! Decomposing a matrix into translation, rotation, scale and skew.

use crate::harness::Registry;
use ferroui_base::Matrix;

static S_DATA: Matrix = Matrix::IDENTITY;

pub struct MatrixBenchmarks;

impl MatrixBenchmarks {
    pub fn new() -> Self {
        Self
    }

    pub fn decompose(&self) -> bool {
        Matrix::try_decompose_transform(S_DATA).is_some()
    }

    /// A matrix the compiler does not know, and every part of the result read: in `decompose` it may work out the
    /// answer when it compiles, and leave nothing to run.
    pub fn decompose_unknown(&self) -> f64 {
        let matrix = std::hint::black_box(Matrix::new(1.2, 0.5, -0.4, 0.9, 10.0, 20.0));
        Matrix::try_decompose_transform(matrix).map_or(0.0, |parts| {
            parts.translate.x + parts.translate.y + parts.scale.x + parts.scale.y + parts.skew.x + parts.skew.y + parts.angle
        })
    }
}

impl Default for MatrixBenchmarks {
    fn default() -> Self {
        Self::new()
    }
}

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("visuals", "MatrixBenchmarks");
    class.benchmark("decompose", "", MatrixBenchmarks::new, |b| b.decompose()).baseline();
    class.benchmark("decompose_unknown", "", MatrixBenchmarks::new, |b| b.decompose_unknown());
}

#[cfg(test)]
mod tests {
    #[test]
    fn matrix_benchmarks() {
        crate::harness::smoke_class(super::register, "MatrixBenchmarks");
    }
}
