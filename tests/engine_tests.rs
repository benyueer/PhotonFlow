use img_full::data::document::{AdjustmentStack, Exposure, WhiteBalance};
use img_full::data::history::{History, HistoryAction};
use img_full::engine::adjustments::exposure::ExposureNode;
use img_full::engine::pipeline::PipelineNode;

#[test]
fn test_adjustment_stack_default() {
    let stack = AdjustmentStack::default();
    assert!(stack.is_empty());
    assert_eq!(stack.len(), 0);
}

#[test]
fn test_adjustment_stack_set_exposure() {
    let mut stack = AdjustmentStack::default();
    stack.set_exposure(Exposure {
        exposure: 1.0,
        contrast: 0.0,
        highlights: 0.0,
        shadows: 0.0,
        whites: 0.0,
        blacks: 0.0,
    });
    assert_eq!(stack.len(), 1);
    assert!(!stack.is_empty());
}

#[test]
fn test_adjustment_stack_set_white_balance() {
    let mut stack = AdjustmentStack::default();
    stack.set_white_balance(WhiteBalance {
        temperature: 50.0,
        tint: -20.0,
    });
    assert_eq!(stack.len(), 1);
}

#[test]
fn test_adjustment_stack_multiple() {
    let mut stack = AdjustmentStack::default();
    stack.set_exposure(Exposure {
        exposure: 1.0,
        contrast: 0.0,
        highlights: 0.0,
        shadows: 0.0,
        whites: 0.0,
        blacks: 0.0,
    });
    stack.set_white_balance(WhiteBalance {
        temperature: 50.0,
        tint: -20.0,
    });
    assert_eq!(stack.len(), 2);
}

#[test]
fn test_history_undo_redo() {
    let mut stack = AdjustmentStack::default();
    let mut history = History::new();

    assert!(!history.can_undo());
    assert!(!history.can_redo());

    // Push an exposure change
    let exp = Exposure {
        exposure: 1.0,
        contrast: 0.0,
        highlights: 0.0,
        shadows: 0.0,
        whites: 0.0,
        blacks: 0.0,
    };
    history.push(
        HistoryAction::SetExposure(Some(exp)),
        "Set exposure".to_string(),
        &mut stack,
    );
    assert_eq!(stack.len(), 1);
    assert!(history.can_undo());
    assert!(!history.can_redo());

    // Undo
    assert!(history.undo(&mut stack));
    assert!(stack.is_empty());
    assert!(!history.can_undo());
    assert!(history.can_redo());

    // Redo
    assert!(history.redo(&mut stack));
    assert_eq!(stack.len(), 1);
    assert!(stack.exposure.is_some());
}

#[test]
fn test_history_truncates_redo_on_new_action() {
    let mut stack = AdjustmentStack::default();
    let mut history = History::new();

    // Push first action
    history.push(
        HistoryAction::SetExposure(Some(Exposure {
            exposure: 1.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
        })),
        "Set exposure".to_string(),
        &mut stack,
    );

    // Push second action
    history.push(
        HistoryAction::SetWhiteBalance(Some(WhiteBalance {
            temperature: 50.0,
            tint: -20.0,
        })),
        "Set white balance".to_string(),
        &mut stack,
    );
    assert_eq!(stack.len(), 2);

    // Undo once
    history.undo(&mut stack);
    assert_eq!(stack.len(), 1);

    // Push a new action - should truncate the redo history
    history.push(
        HistoryAction::SetWhiteBalance(Some(WhiteBalance {
            temperature: 30.0,
            tint: 0.0,
        })),
        "New white balance".to_string(),
        &mut stack,
    );
    assert_eq!(stack.len(), 2);
    assert!(!history.can_redo()); // redo was truncated
}

#[test]
fn test_exposure_node() {
    let node = ExposureNode::new(1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let input = vec![128u8; 4]; // One RGBA pixel
    let mut output = vec![0u8; 4];

    node.execute(&input, &mut output);

    // Exposure +1.0 EV should double brightness
    assert!(output[0] > 128);
}
