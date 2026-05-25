use std::collections::HashSet;

pub type NodeId = usize;

/// A single adjustment step in the pipeline.
/// Phase 1: CPU-based (input/output are RGBA byte slices).
/// Phase 2: GPU compute shaders.
pub trait PipelineNode: Send + Sync {
    fn name(&self) -> &str;
    fn params_hash(&self) -> u64;
    fn execute(&self, input: &[u8], output: &mut [u8]);
}

/// Linear adjustment pipeline. NOT a DAG.
/// Order: WhiteBalance -> Exposure -> Curves -> HSL -> ...
pub struct AdjustmentPipeline {
    nodes: Vec<Box<dyn PipelineNode>>,
    dirty: HashSet<NodeId>,
    params_hashes: Vec<u64>,
}

impl AdjustmentPipeline {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            dirty: HashSet::new(),
            params_hashes: Vec::new(),
        }
    }

    pub fn add_node(&mut self, node: Box<dyn PipelineNode>) -> NodeId {
        let id = self.nodes.len();
        let hash = node.params_hash();
        self.nodes.push(node);
        self.params_hashes.push(hash);
        self.dirty.insert(id);
        id
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_dirty(&self, id: NodeId) -> bool {
        self.dirty.contains(&id)
    }

    /// Mark node dirty and propagate forward to all subsequent nodes
    pub fn mark_dirty(&mut self, id: NodeId) {
        for i in id..self.nodes.len() {
            self.dirty.insert(i);
        }
    }

    pub fn mark_clean(&mut self, id: NodeId) {
        self.dirty.remove(&id);
    }

    pub fn mark_all_clean(&mut self) {
        self.dirty.clear();
    }

    /// Update node params and mark dirty if changed
    pub fn update_params(&mut self, id: NodeId, new_hash: u64) {
        if self.params_hashes[id] != new_hash {
            self.params_hashes[id] = new_hash;
            self.mark_dirty(id);
        }
    }

    /// Execute the full pipeline on a tile.
    /// Uses double-buffering to avoid allocation per node.
    pub fn execute(&mut self, tile_input: &[u8]) -> Vec<u8> {
        let tile_size = tile_input.len();
        let mut buffer_a = vec![0u8; tile_size];
        let mut buffer_b = vec![0u8; tile_size];

        buffer_a.copy_from_slice(tile_input);

        for (i, node) in self.nodes.iter().enumerate() {
            if self.dirty.contains(&i) {
                node.execute(&buffer_a, &mut buffer_b);
                std::mem::swap(&mut buffer_a, &mut buffer_b);
                self.dirty.remove(&i);
            }
        }

        buffer_a
    }

    pub fn node(&self, id: NodeId) -> &dyn PipelineNode {
        self.nodes[id].as_ref()
    }
}
