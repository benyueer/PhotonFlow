use img_full::engine::pipeline::{AdjustmentPipeline, PipelineNode};

struct MockNode {
    name: String,
    params: f32,
}

impl PipelineNode for MockNode {
    fn name(&self) -> &str { &self.name }
    fn params_hash(&self) -> u64 { self.params.to_bits() as u64 }
    fn execute(&self, _input: &[u8], output: &mut [u8]) {
        output.fill(42);
    }
}

#[test]
fn test_pipeline_linear() {
    let mut pipeline = AdjustmentPipeline::new();
    let n1 = pipeline.add_node(Box::new(MockNode { name: "a".into(), params: 1.0 }));
    let n2 = pipeline.add_node(Box::new(MockNode { name: "b".into(), params: 2.0 }));

    assert_eq!(pipeline.node_count(), 2);
    assert!(pipeline.is_dirty(n1));
}

#[test]
fn test_dirty_propagation() {
    let mut pipeline = AdjustmentPipeline::new();
    let n1 = pipeline.add_node(Box::new(MockNode { name: "a".into(), params: 1.0 }));
    let n2 = pipeline.add_node(Box::new(MockNode { name: "b".into(), params: 2.0 }));

    pipeline.mark_clean(n1);
    pipeline.mark_clean(n2);
    assert!(!pipeline.is_dirty(n1));
    assert!(!pipeline.is_dirty(n2));

    pipeline.mark_dirty(n1);
    assert!(pipeline.is_dirty(n1));
    assert!(pipeline.is_dirty(n2)); // Should propagate forward
}

#[test]
fn test_execute_passes_through() {
    let mut pipeline = AdjustmentPipeline::new();
    pipeline.add_node(Box::new(MockNode { name: "a".into(), params: 1.0 }));

    let input = vec![128u8; 4];
    let output = pipeline.execute(&input);
    assert_eq!(output, vec![42u8; 4]);
}
