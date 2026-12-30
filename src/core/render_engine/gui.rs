use std::collections::HashSet;

use glam::{Vec2, Vec4, Vec4Swizzles};
use wgpu::vertex_attr_array;

use crate::{
    core::{
        input_manager::{InputManager, KeyCode},
        render_engine::{
            RenderEngine,
            buffer::VecBuffer,
            gui::font_renderer::{FontAtlasTextureId, FontSpecification},
            pipeline::{
                PipelineLayoutDescriptor, VertexState, create_default_pipeline2d_descriptor,
                create_render_pipeline_from_descriptor, create_shader,
            },
            texture::TextureId,
        },
        utilities::{SecondaryMap, SlotMap, SparseSecondaryMap},
    },
    define_slot_key, include_str_from_project_path,
};

pub mod font_renderer;
pub mod widgets;

define_slot_key! {
    pub struct GuiTreeId;
    pub struct GuiNodeId;
}

#[derive(Copy, Clone, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone)]
pub struct LabelProperties {
    pub text: String,
    pub font_id: FontAtlasTextureId,
    pub font_size: f32,
    pub align_x: TextAlign,
    pub align_y: TextAlign,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum ImageFit {
    #[default]
    Stretch,
    /// Scales the image uniformly within the rect without cropping
    Contain,
    /// Scales uniformly to fill the rect with cropping
    Cover,
    /// Centers the image at its source_size without scaling
    Original,
}

#[derive(Clone, Copy)]
pub struct ImageProperties {
    pub texture_id: TextureId,
    pub uv_bounds: Vec4,
    pub image_fit: ImageFit,
    pub source_size: Vec2,
    pub mirror_x: bool,
    pub mirror_y: bool,
    // TODO add 9-slice support
}

pub enum Widget {
    Button,
    Container,
    Image,
    Label,
}

pub struct ShapedGlyph {
    pub offset: Vec2,
    pub size: Vec2,
    pub uv_bounds: Vec4,
}

#[derive(Default)]
pub struct TextCache {
    pub shaped_glyphs: Vec<ShapedGlyph>,
    pub text_bounds: Vec2,
}

#[derive(Copy, Clone)]
pub enum GuiEvent {
    HoverEnter,
    HoverExit,
    MouseClick {
        mouse_button: KeyCode,
    },
    MouseDown {
        logical_mouse_coordinates: Vec2,
        mouse_button: KeyCode,
    },
    MouseRelease {
        logical_mouse_coordinates: Vec2,
        mouse_button: KeyCode,
    },
}

struct GuiPendingEvent {
    node_tree_pair: GuiTreeNodeIdPair,
    event: GuiEvent,
}

#[derive(Copy, Clone, Default)]
pub struct GuiStyleAttributeModifiers {
    pub fill_color: Option<Vec4>,
    pub border_color: Option<Vec4>,
    pub border_width: Option<f32>,
    pub corner_radii: Option<Vec4>,
    pub image: Option<ImageProperties>,
}

#[derive(Copy, Clone, Default)]
pub struct GuiStyleAndImageAttributes {
    pub style: GuiStyleAttributes,
    pub image: Option<ImageProperties>,
}

#[derive(Copy, Clone, Default)]
pub struct ButtonStyle {
    pub normal_style: GuiStyleAndImageAttributes,
    pub hovered_style: Option<GuiStyleAttributeModifiers>,
    pub pressed_style: Option<GuiStyleAttributeModifiers>,
    pub disabled_style: Option<GuiStyleAttributeModifiers>,
}

#[derive(Copy, Clone, Default, Eq, PartialEq)]
pub enum ButtonState {
    #[default]
    Normal,
    Hovered,
    Pressed,
    Disabled,
}

pub struct GuiContextSecondaryMaps {
    gui_rects: SecondaryMap<GuiNodeId, GuiRect>,
    pub text_cache: SparseSecondaryMap<GuiNodeId, TextCache>,
    pub button_states: SparseSecondaryMap<GuiNodeId, ButtonState>,
    pub button_styles: SparseSecondaryMap<GuiNodeId, ButtonStyle>,
    pub image_properties: SparseSecondaryMap<GuiNodeId, ImageProperties>,
    pub label_properties: SparseSecondaryMap<GuiNodeId, LabelProperties>,
}

impl GuiContextSecondaryMaps {
    fn new() -> Self {
        Self {
            gui_rects: SecondaryMap::new(),
            text_cache: SparseSecondaryMap::new(),
            button_states: SparseSecondaryMap::new(),
            button_styles: SparseSecondaryMap::new(),
            image_properties: SparseSecondaryMap::new(),
            label_properties: SparseSecondaryMap::new(),
        }
    }
}

type GuiEventCallbackFn = Box<
    dyn FnMut(GuiEvent, GuiNodeId, &mut SlotMap<GuiNodeId, GuiNode>, &mut GuiContextSecondaryMaps),
>;

pub struct GuiContext {
    pub nodes: SlotMap<GuiNodeId, GuiNode>,
    pub secondary_maps: GuiContextSecondaryMaps,
    pub event_handler_callback: SparseSecondaryMap<GuiNodeId, GuiEventCallbackFn>,
    pub font_metrics: Vec<FontSpecification>,
}

impl GuiContext {
    fn new() -> Self {
        Self {
            nodes: SlotMap::new(),
            secondary_maps: GuiContextSecondaryMaps::new(),
            event_handler_callback: SparseSecondaryMap::new(),
            font_metrics: Vec::new(),
        }
    }
}

pub struct GuiTrees {
    trees: SlotMap<GuiTreeId, GuiTree>,
    draw_order: Vec<GuiTreeId>,
}

impl GuiTrees {
    fn new() -> Self {
        Self {
            trees: SlotMap::new(),
            draw_order: Vec::new(),
        }
    }

    pub fn create_tree(&mut self, root_key: GuiNodeId) -> GuiTreeId {
        let id = self.trees.insert(GuiTree::new(root_key));
        self.trees.get_mut(id).unwrap().id = id;
        self.draw_order.push(id);
        id
    }

    pub fn remove_tree(&mut self, tree_key: GuiTreeId) -> Option<GuiTree> {
        self.draw_order.retain(|&t| t != tree_key);
        self.trees.remove(tree_key)
    }

    pub fn get_tree(&self, tree_key: GuiTreeId) -> Option<&GuiTree> {
        self.trees.get(tree_key)
    }

    pub fn get_tree_mut(&mut self, tree_key: GuiTreeId) -> Option<&mut GuiTree> {
        self.trees.get_mut(tree_key)
    }

    pub fn bring_tree_to_front(&mut self, tree_key: GuiTreeId) {
        if self.trees.contains_key(tree_key) {
            self.draw_order.retain(|&t| t != tree_key);
            self.draw_order.push(tree_key);
        }
    }
}

pub struct GuiTree {
    id: GuiTreeId,
    root: GuiNodeId,
    order_cache: Vec<GuiNodeId>,
    order_dirty: bool,
    render_dirty: bool,
}

impl GuiTree {
    pub fn new(root: GuiNodeId) -> Self {
        Self {
            id: GuiTreeId {
                index: 0,
                version: 0,
            },
            root,
            order_cache: Vec::new(),
            order_dirty: true,
            render_dirty: true,
        }
    }

    //Iterative depth-first search to create the order cache
    fn update_order_cache(&mut self, gui_context: &GuiContext) {
        self.order_cache.clear();

        let mut stack = vec![self.root];
        while let Some(key) = stack.pop() {
            if let Some(node) = gui_context.nodes.get(key) {
                self.order_cache.push(key);

                //Push children in reverse order to the first child is popped next
                for &child in node.children.iter().rev() {
                    stack.push(child);
                }
            }
        }

        self.order_dirty = false;
    }

    pub fn mark_measure_arrange_dirty(&mut self, gui_context: &mut GuiContext, key: GuiNodeId) {
        let mut current_key = Some(key);

        while let Some(node_key) = current_key {
            if let Some(node) = gui_context.nodes.get_mut(node_key) {
                if node.measure_arrange_dirty {
                    break;
                } else {
                    node.measure_arrange_dirty = true;
                    current_key = node.parent;
                }
            } else {
                break;
            }
        }
    }

    pub fn add_child(
        &mut self,
        gui_context: &mut GuiContext,
        parent_key: GuiNodeId,
        child_key: GuiNodeId,
    ) {
        let old_parent_key_option = if let Some(child_node) = gui_context.nodes.get_mut(child_key) {
            let old_parent = child_node.parent;
            child_node.parent = Some(parent_key);
            old_parent
        } else {
            None
        };

        if let Some(old_parent_key) = old_parent_key_option {
            if let Some(old_parent_node) = gui_context.nodes.get_mut(old_parent_key) {
                old_parent_node.children.retain(|&c| c != child_key);
                self.mark_measure_arrange_dirty(gui_context, old_parent_key);
            }
        }

        if let Some(parent_node) = gui_context.nodes.get_mut(parent_key) {
            parent_node.children.push(child_key);
        }

        self.render_dirty = true;
        self.order_dirty = true;
        self.mark_measure_arrange_dirty(gui_context, child_key);
    }

    // This function removes the child from its parent but does not delete from the SlotMap
    pub fn detach(&mut self, gui_context: &mut GuiContext, node_key: GuiNodeId) {
        if let Some(node) = gui_context.nodes.get_mut(node_key) {
            let old_parent_option = node.parent;
            node.parent = None;

            if let Some(old_parent_key) = old_parent_option {
                if let Some(old_parent_node) = gui_context.nodes.get_mut(old_parent_key) {
                    old_parent_node.children.retain(|&k| k != node_key);

                    // Only set these flags if there was a parent. Otherwise this node was a root and its detach did nothing to the tree
                    self.order_dirty = true;
                    self.render_dirty = true;
                    self.mark_measure_arrange_dirty(gui_context, node_key);
                }
            }
        }
    }

    pub fn despawn_subtree(&mut self, gui_context: &mut GuiContext, node_key: GuiNodeId) {
        // Detach first to remove any parent node reference
        self.detach(gui_context, node_key);

        // Perform a depth first search that adds children to the list and then remove the node from the SlotMap
        let mut stack = vec![self.root];
        while let Some(key) = stack.pop() {
            if let Some(node) = gui_context.nodes.get(key) {
                //Push children in reverse order to the first child is popped next
                for &child in node.children.iter().rev() {
                    stack.push(child);
                }
            }

            gui_context.nodes.remove(key);
        }
    }

    pub fn set_fill_color(
        &mut self,
        gui_context: &mut GuiContext,
        key: GuiNodeId,
        fill_color: Vec4,
    ) {
        if let Some(node) = gui_context.nodes.get_mut(key) {
            if node.style_attributes.fill_color != fill_color {
                node.style_attributes.fill_color = fill_color;
                self.render_dirty = true;
            }
        }
    }

    pub fn set_border_color(
        &mut self,
        gui_context: &mut GuiContext,
        key: GuiNodeId,
        border_color: Vec4,
    ) {
        if let Some(node) = gui_context.nodes.get_mut(key) {
            if node.style_attributes.border_color != border_color {
                node.style_attributes.border_color = border_color;
                self.render_dirty = true;
            }
        }
    }

    pub fn set_corner_radii(
        &mut self,
        gui_context: &mut GuiContext,
        key: GuiNodeId,
        corner_radii: Vec4,
    ) {
        if let Some(node) = gui_context.nodes.get_mut(key) {
            if node.style_attributes.corner_radii != corner_radii {
                node.style_attributes.corner_radii = corner_radii;
                self.render_dirty = true;
            }
        }
    }

    pub fn set_border_width(
        &mut self,
        gui_context: &mut GuiContext,
        key: GuiNodeId,
        border_width: f32,
    ) {
        if let Some(node) = gui_context.nodes.get_mut(key) {
            if node.style_attributes.border_width != border_width {
                node.style_attributes.border_width = border_width;
                self.render_dirty = true;
            }
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Default)]
pub enum HitType {
    #[default]
    Ignore,
    /// Hit event is consumed by this node
    Consume,
}

pub struct GuiNode {
    pub parent: Option<GuiNodeId>,
    pub children: Vec<GuiNodeId>,
    pub layout_attributes: GuiLayoutAttributes,
    pub style_attributes: GuiStyleAttributes,
    pub widget_type: Widget,
    pub hit_type: HitType,
    pub measure_arrange_dirty: bool,
}

#[derive(Copy, Clone, Eq, PartialEq, Hash)]
struct GuiTreeNodeIdPair {
    gui_tree_id: GuiTreeId,
    gui_node_id: GuiNodeId,
}

struct MousePointerState {
    /// Captures the node that the mouse is currently over
    hovered_node: Option<GuiTreeNodeIdPair>,
    /// Captures the node that was activated by a left mouse button press
    left_pressed_node: Option<GuiTreeNodeIdPair>,
    /// Captures the node that was activated by a right mouse button press
    right_pressed_node: Option<GuiTreeNodeIdPair>,
}

impl MousePointerState {
    fn new() -> Self {
        Self {
            hovered_node: None,
            left_pressed_node: None,
            right_pressed_node: None,
        }
    }
}

pub struct GuiManager {
    pub gui_context: GuiContext,
    pub gui_trees: GuiTrees,
    mouse_pointer_state: MousePointerState,
    pub logical_window_size: Vec2,
    pub screen_resized: bool,
}

impl GuiManager {
    pub fn new(logical_window_size: Vec2) -> Self {
        Self {
            gui_context: GuiContext::new(),
            gui_trees: GuiTrees::new(),
            mouse_pointer_state: MousePointerState::new(),
            logical_window_size,
            screen_resized: false,
        }
    }

    pub fn update_window_size_on_resize(&mut self, logical_window_size: Vec2) {
        self.screen_resized = true;
        self.logical_window_size = logical_window_size;
    }

    pub fn update(&mut self, input_handler: &InputManager) {
        let mut mouse_event_captured = false;

        let mut pending_gui_event_list = Vec::new();

        for &gui_tree_key in &self.gui_trees.draw_order {
            if let Some(gui_tree) = self.gui_trees.trees.get_mut(gui_tree_key) {
                // If the screen is resized mark all the trees to re-create their render data
                gui_tree.render_dirty |= self.screen_resized;

                // Update the order cache if it is dirty
                if gui_tree.order_dirty {
                    gui_tree.update_order_cache(&self.gui_context);
                }

                Self::compute_layout(
                    gui_tree,
                    &mut self.gui_context,
                    self.logical_window_size.x,
                    self.logical_window_size.y,
                    self.screen_resized,
                );

                if !mouse_event_captured {
                    mouse_event_captured = Self::get_mouse_event_captured(
                        gui_tree,
                        &self.gui_context.nodes,
                        &self.gui_context.secondary_maps,
                        &mut self.mouse_pointer_state,
                        &mut pending_gui_event_list,
                        input_handler,
                    );
                }
            }
        }

        if !mouse_event_captured {
            if let Some(hovered_pair) = self.mouse_pointer_state.hovered_node {
                pending_gui_event_list.push(GuiPendingEvent {
                    node_tree_pair: hovered_pair,
                    event: GuiEvent::HoverExit,
                });
            }

            self.mouse_pointer_state.hovered_node = None;
        }

        let left_mouse_key_state = input_handler.get_key_state("left_mouse").unwrap();
        let right_mouse_key_state = input_handler.get_key_state("right_mouse").unwrap();

        if let Some(hovered_pair) = self.mouse_pointer_state.hovered_node {
            if left_mouse_key_state.get_is_down() {
                self.mouse_pointer_state.left_pressed_node = Some(hovered_pair);
                pending_gui_event_list.push(GuiPendingEvent {
                    node_tree_pair: hovered_pair,
                    event: GuiEvent::MouseDown {
                        logical_mouse_coordinates: input_handler.get_mouse_logical(),
                        mouse_button: KeyCode::MouseLeft,
                    },
                });
            }

            if left_mouse_key_state.get_was_released() {
                if let Some(left_pressed_pair) = self.mouse_pointer_state.left_pressed_node {
                    if left_pressed_pair.gui_node_id == hovered_pair.gui_node_id {
                        pending_gui_event_list.push(GuiPendingEvent {
                            node_tree_pair: left_pressed_pair,
                            event: GuiEvent::MouseClick {
                                mouse_button: KeyCode::MouseLeft,
                            },
                        });
                    }
                }
            }

            if right_mouse_key_state.get_is_down() {
                self.mouse_pointer_state.right_pressed_node = Some(hovered_pair);
                pending_gui_event_list.push(GuiPendingEvent {
                    node_tree_pair: hovered_pair,
                    event: GuiEvent::MouseDown {
                        logical_mouse_coordinates: input_handler.get_mouse_logical(),
                        mouse_button: KeyCode::MouseRight,
                    },
                });
            }

            if right_mouse_key_state.get_was_released() {
                if let Some(right_pressed_node) = self.mouse_pointer_state.right_pressed_node {
                    if right_pressed_node.gui_node_id == hovered_pair.gui_node_id {
                        pending_gui_event_list.push(GuiPendingEvent {
                            node_tree_pair: hovered_pair,
                            event: GuiEvent::MouseClick {
                                mouse_button: KeyCode::MouseRight,
                            },
                        });
                    }
                }
            }
        }

        if left_mouse_key_state.get_was_released() {
            if let Some(left_pressed_pair) = self.mouse_pointer_state.left_pressed_node {
                pending_gui_event_list.push(GuiPendingEvent {
                    node_tree_pair: left_pressed_pair,
                    event: GuiEvent::MouseRelease {
                        logical_mouse_coordinates: input_handler.get_mouse_logical(),
                        mouse_button: KeyCode::MouseLeft,
                    },
                });
            }

            self.mouse_pointer_state.left_pressed_node = None;
        }

        if right_mouse_key_state.get_was_released() {
            if let Some(right_pressed_pair) = self.mouse_pointer_state.right_pressed_node {
                pending_gui_event_list.push(GuiPendingEvent {
                    node_tree_pair: right_pressed_pair,
                    event: GuiEvent::MouseRelease {
                        logical_mouse_coordinates: input_handler.get_mouse_logical(),
                        mouse_button: KeyCode::MouseRight,
                    },
                });
            }

            self.mouse_pointer_state.right_pressed_node = None;
        }

        let mut unique_nodes_with_events = HashSet::new();
        for pending_gui_event in pending_gui_event_list.drain(..) {
            if let Some(callback) = self
                .gui_context
                .event_handler_callback
                .get_mut(pending_gui_event.node_tree_pair.gui_node_id)
            {
                callback(
                    pending_gui_event.event,
                    pending_gui_event.node_tree_pair.gui_node_id,
                    &mut self.gui_context.nodes,
                    &mut self.gui_context.secondary_maps,
                );
            }

            unique_nodes_with_events.insert(pending_gui_event.node_tree_pair);
        }

        for tree_node_pair in unique_nodes_with_events.drain() {
            self.update_node_visuals(tree_node_pair);
        }

        self.screen_resized = false;
    }

    fn get_mouse_event_captured(
        gui_tree: &GuiTree,
        nodes: &SlotMap<GuiNodeId, GuiNode>,
        secondary_maps: &GuiContextSecondaryMaps,
        mouse_pointer_state: &mut MousePointerState,
        pending_event_list: &mut Vec<GuiPendingEvent>,
        input_handler: &InputManager,
    ) -> bool {
        for &key in gui_tree.order_cache.iter().rev() {
            if let Some(node) = nodes.get(key) {
                match node.hit_type {
                    HitType::Ignore => {}
                    HitType::Consume => {
                        if let Some(rect) = secondary_maps.gui_rects.get(key) {
                            if rect.contains_mouse(input_handler.get_mouse_logical()) {
                                if let Some(hovered_pair) = mouse_pointer_state.hovered_node {
                                    if hovered_pair.gui_node_id != key {
                                        pending_event_list.push(GuiPendingEvent {
                                            node_tree_pair: hovered_pair,
                                            event: GuiEvent::HoverExit,
                                        });

                                        pending_event_list.push(GuiPendingEvent {
                                            node_tree_pair: GuiTreeNodeIdPair {
                                                gui_tree_id: gui_tree.id,
                                                gui_node_id: key,
                                            },
                                            event: GuiEvent::HoverEnter,
                                        });
                                        mouse_pointer_state.hovered_node =
                                            Some(GuiTreeNodeIdPair {
                                                gui_tree_id: gui_tree.id,
                                                gui_node_id: key,
                                            });
                                    }
                                } else {
                                    pending_event_list.push(GuiPendingEvent {
                                        node_tree_pair: GuiTreeNodeIdPair {
                                            gui_tree_id: gui_tree.id,
                                            gui_node_id: key,
                                        },
                                        event: GuiEvent::HoverEnter,
                                    });
                                    mouse_pointer_state.hovered_node = Some(GuiTreeNodeIdPair {
                                        gui_tree_id: gui_tree.id,
                                        gui_node_id: key,
                                    });
                                }
                                return true;
                            }
                        }
                    }
                }
            }
        }

        false
    }

    fn update_node_visuals(&mut self, pair: GuiTreeNodeIdPair) {
        if let Some(node) = self.gui_context.nodes.get_mut(pair.gui_node_id)
            && let Some(tree) = self.gui_trees.get_tree_mut(pair.gui_tree_id)
        {
            match node.widget_type {
                Widget::Button => {
                    if let Some(button_state) = self
                        .gui_context
                        .secondary_maps
                        .button_states
                        .get_mut(pair.gui_node_id)
                    {
                        let is_hovered =
                            if let Some(hovered_pair) = self.mouse_pointer_state.hovered_node {
                                pair.gui_node_id == hovered_pair.gui_node_id
                            } else {
                                false
                            };

                        let is_pressed = if let Some(left_pressed_pair) =
                            self.mouse_pointer_state.left_pressed_node
                        {
                            pair.gui_node_id == left_pressed_pair.gui_node_id
                        } else {
                            false
                        };

                        let next_state = match (is_hovered, is_pressed) {
                            (true, true) => ButtonState::Pressed,
                            (true, false) | (false, true) => ButtonState::Hovered,
                            (false, false) => ButtonState::Normal,
                        };

                        if *button_state != next_state {
                            *button_state = next_state;

                            if let Some(button_style) = self
                                .gui_context
                                .secondary_maps
                                .button_styles
                                .get(pair.gui_node_id)
                            {
                                let mut render_dirty = false;
                                match next_state {
                                    ButtonState::Normal => {
                                        node.style_attributes = button_style.normal_style.style;
                                        if let Some(normal_style_image_props) =
                                            button_style.normal_style.image
                                        {
                                            if let Some(image_props) = self
                                                .gui_context
                                                .secondary_maps
                                                .image_properties
                                                .get_mut(pair.gui_node_id)
                                            {
                                                *image_props = normal_style_image_props;
                                            }
                                        }
                                        render_dirty = true;
                                    }
                                    ButtonState::Hovered => {
                                        if let Some(hovered_style) = button_style.hovered_style {
                                            if let Some(fill_color) = hovered_style.fill_color {
                                                node.style_attributes.fill_color = fill_color;
                                                render_dirty = true;
                                            }
                                            if let Some(border_color) = hovered_style.border_color {
                                                node.style_attributes.border_color = border_color;
                                                render_dirty = true;
                                            }
                                            if let Some(border_width) = hovered_style.border_width {
                                                node.style_attributes.border_width = border_width;
                                                render_dirty = true;
                                            }
                                            if let Some(corner_radii) = hovered_style.corner_radii {
                                                node.style_attributes.corner_radii = corner_radii;
                                                render_dirty = true;
                                            }
                                            if let Some(hovered_style_image_props) =
                                                hovered_style.image
                                            {
                                                if let Some(image_props) = self
                                                    .gui_context
                                                    .secondary_maps
                                                    .image_properties
                                                    .get_mut(pair.gui_node_id)
                                                {
                                                    *image_props = hovered_style_image_props;
                                                }
                                            }
                                        }
                                    }
                                    ButtonState::Pressed => {
                                        if let Some(pressed_style) = button_style.pressed_style {
                                            if let Some(fill_color) = pressed_style.fill_color {
                                                node.style_attributes.fill_color = fill_color;
                                                render_dirty = true;
                                            }
                                            if let Some(border_color) = pressed_style.border_color {
                                                node.style_attributes.border_color = border_color;
                                                render_dirty = true;
                                            }
                                            if let Some(border_width) = pressed_style.border_width {
                                                node.style_attributes.border_width = border_width;
                                                render_dirty = true;
                                            }
                                            if let Some(corner_radii) = pressed_style.corner_radii {
                                                node.style_attributes.corner_radii = corner_radii;
                                                render_dirty = true;
                                            }
                                            if let Some(pressed_style_image_props) =
                                                pressed_style.image
                                            {
                                                if let Some(image_props) = self
                                                    .gui_context
                                                    .secondary_maps
                                                    .image_properties
                                                    .get_mut(pair.gui_node_id)
                                                {
                                                    *image_props = pressed_style_image_props;
                                                }
                                            }
                                        }
                                    }
                                    ButtonState::Disabled => todo!(),
                                }
                                tree.render_dirty = render_dirty;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn compute_layout(
        gui_tree: &GuiTree,
        gui_context: &mut GuiContext,
        viewport_width: f32,
        viewport_height: f32,
        screen_resized: bool,
    ) {
        // Bottom-Up Pass (Measure Widgets from Leaves -> Root)
        // Order cache is a depth-first search so the reverse order visits all children before its parent
        for &key in gui_tree.order_cache.iter().rev() {
            Self::measure_pass(
                key,
                &gui_context.nodes,
                &mut gui_context.secondary_maps,
                &gui_context.font_metrics,
                screen_resized,
            );
        }

        // Top-Down Pass (Arrange and Position from Root -> Leaves)
        for &key in &gui_tree.order_cache {
            if let Some(node) = gui_context.nodes.get(key) {
                if node.measure_arrange_dirty || screen_resized {
                    if let GuiPositionMode::Anchored {
                        anchor_left,
                        anchor_top,
                        anchor_right,
                        anchor_bottom,
                        anchor_offset_left,
                        anchor_offset_top,
                        anchor_offset_right,
                        anchor_offset_bottom,
                    } = node.layout_attributes.position_mode
                    {
                        // Use the viewport if there is not a parent for the position and size (i.e. node is the root)
                        let (parent_position, parent_size) = match node.parent {
                            Some(parent_key) => {
                                match gui_context.secondary_maps.gui_rects.get(parent_key) {
                                    Some(parent_node) => {
                                        (parent_node.final_position, parent_node.final_size)
                                    }
                                    None => (Vec2::default(), Vec2::default()),
                                }
                            }
                            None => (
                                Vec2::new(0.0, 0.0),
                                Vec2::new(viewport_width, viewport_height),
                            ),
                        };

                        // Calculate the final position and final size of the anchored node
                        Self::arrange_anchored(
                            key,
                            &mut gui_context.secondary_maps,
                            node.layout_attributes.min_size,
                            node.layout_attributes.max_size,
                            anchor_left,
                            anchor_top,
                            anchor_right,
                            anchor_bottom,
                            anchor_offset_left,
                            anchor_offset_top,
                            anchor_offset_right,
                            anchor_offset_bottom,
                            parent_position,
                            parent_size,
                        );
                    }

                    // The final position and size of this node are already calculated from a previous pass or through the anchored method
                    Self::arrange_pass(
                        key,
                        node,
                        &gui_context.nodes,
                        &mut gui_context.secondary_maps,
                    );
                }
            }

            if let Some(node) = gui_context.nodes.get_mut(key) {
                node.measure_arrange_dirty = false;
            }
        }
    }

    pub fn measure_pass(
        key: GuiNodeId,
        nodes: &SlotMap<GuiNodeId, GuiNode>,
        secondary_maps: &mut GuiContextSecondaryMaps,
        font_metrics: &Vec<FontSpecification>,
        screen_resized: bool,
    ) {
        if let Some(node) = nodes.get(key) {
            if node.measure_arrange_dirty || screen_resized {
                let desired_size = match node.widget_type {
                    Widget::Container | Widget::Button => {
                        Self::aggregate_children(node, nodes, secondary_maps).clamp(
                            node.layout_attributes.min_size,
                            node.layout_attributes.max_size,
                        )
                    }
                    Widget::Label => {
                        if let Some(label_props) = secondary_maps.label_properties.get(key) {
                            let text_cache =
                                if let Some(text_cache) = secondary_maps.text_cache.get_mut(key) {
                                    text_cache.text_bounds = Vec2::splat(0.0);
                                    text_cache.shaped_glyphs.clear();
                                    text_cache
                                } else {
                                    secondary_maps.text_cache.insert(key, TextCache::default());
                                    secondary_maps.text_cache.get_mut(key).unwrap()
                                };

                            let font_spec = &font_metrics[label_props.font_id.0 as usize];
                            let mut total_height: f32 = 0.0;
                            let mut cursor_position = 0.0;
                            for character in label_props.text.chars() {
                                let char_spec =
                                    if let Some(char_spec) = font_spec.glyphs.get(&character) {
                                        char_spec
                                    } else {
                                        font_spec.glyphs.get(&'*').unwrap()
                                    };
                                if let Some(size) = char_spec.size {
                                    let mut position = char_spec.position * label_props.font_size;
                                    position.x += cursor_position;

                                    text_cache.shaped_glyphs.push(ShapedGlyph {
                                        offset: position,
                                        size: size * label_props.font_size,
                                        uv_bounds: char_spec.uv_bounds,
                                    });

                                    total_height = total_height.max(size.y);
                                }

                                cursor_position += char_spec.advance * label_props.font_size;
                            }

                            text_cache.text_bounds = Vec2::new(cursor_position, total_height);
                            text_cache.text_bounds
                        } else {
                            Vec2::new(0.0, 0.0)
                        }
                    }
                    Widget::Image => {
                        if let Some(image_props) = secondary_maps.image_properties.get(key) {
                            image_props.source_size.max(node.layout_attributes.min_size)
                        } else {
                            Vec2::new(0.0, 0.0)
                        }
                    }
                };

                let margin_adjusted_desired_size = if let GuiPositionMode::Flow { margin, .. } =
                    node.layout_attributes.position_mode
                {
                    desired_size + margin.size_adjustment()
                } else {
                    desired_size
                };

                secondary_maps.gui_rects.insert(
                    key,
                    GuiRect {
                        final_position: Vec2::default(),
                        final_size: Vec2::default(),
                        desired_size: margin_adjusted_desired_size,
                    },
                );
            }
        }
    }

    fn aggregate_children(
        node: &GuiNode,
        nodes: &SlotMap<GuiNodeId, GuiNode>,
        secondary_maps: &GuiContextSecondaryMaps,
    ) -> Vec2 {
        let mut desired_size = Vec2::new(0.0, 0.0);

        for &key in &node.children {
            if let Some(child_node) = nodes.get(key) {
                if let Some(child_rect) = secondary_maps.gui_rects.get(key) {
                    // Ignored any anchored nodes when calculating total desired size of the parent
                    if let GuiPositionMode::Flow { .. } = child_node.layout_attributes.position_mode
                    {
                        desired_size += child_rect.desired_size;
                    }
                }
            }
        }

        desired_size
    }

    fn arrange_pass(
        key: GuiNodeId,
        node: &GuiNode,
        nodes: &SlotMap<GuiNodeId, GuiNode>,
        secondary_maps: &mut GuiContextSecondaryMaps,
    ) {
        let final_rect = if let Some(rect) = secondary_maps.gui_rects.get(key) {
            rect.clone()
        } else {
            GuiRect::default()
        };
        let padding_adjusted_final_rect_position =
            final_rect.final_position + node.layout_attributes.padding.position_adjustment();
        let padding_adjusted_final_rect_size =
            final_rect.final_size - node.layout_attributes.padding.size_adjustment();
        // If the node has no child layout it will not arrange the child node
        if let Some(child_layout) = node.layout_attributes.child_layout {
            match child_layout {
                ChildLayout::Stack {
                    flex_direction,
                    gap,
                } => {
                    let (flex_index, other_index) = match flex_direction {
                        FlexDirection::Horizontal => (0, 1),
                        FlexDirection::Vertical => (1, 0),
                    };

                    let mut total_desired_extent = 0.0;
                    let mut total_grow = 0.0;
                    let mut total_flow_widgets = 0;

                    for &child_key in &node.children {
                        if let Some(child_node) = nodes.get(child_key) {
                            if let Some(child_rect) = secondary_maps.gui_rects.get(child_key) {
                                if let GuiPositionMode::Flow { grow, .. } =
                                    child_node.layout_attributes.position_mode
                                {
                                    total_desired_extent += child_rect.desired_size[flex_index];
                                    total_grow += grow.max(0.0);
                                    total_flow_widgets += 1;
                                }
                            }
                        }
                    }

                    if total_flow_widgets > 1 {
                        total_desired_extent += gap * (total_flow_widgets - 1) as f32;
                    }

                    let extra_extent = (padding_adjusted_final_rect_size[flex_index]
                        - total_desired_extent)
                        .max(0.0);
                    let mut cursor_position_coordinate =
                        padding_adjusted_final_rect_position[flex_index];

                    for &child_key in &node.children {
                        if let Some(child_node) = nodes.get(child_key) {
                            if let Some(child_rect) = secondary_maps.gui_rects.get_mut(child_key) {
                                if let GuiPositionMode::Flow {
                                    grow,
                                    align_self,
                                    margin,
                                } = child_node.layout_attributes.position_mode
                                {
                                    let grow_share = if total_grow > 0.0 && grow > 0.0 {
                                        extra_extent * (grow / total_grow)
                                    } else {
                                        0.0
                                    };

                                    let margin_size_adjust = margin.size_adjustment();
                                    let margin_position_adjust = margin.position_adjustment();

                                    let outer_target_extent =
                                        child_rect.desired_size[flex_index] + grow_share;

                                    let (inner_secondary_extent, secondary_offset) =
                                        match align_self {
                                            GuiAlign::Start => {
                                                let extent = child_rect.desired_size[other_index]
                                                    - margin_size_adjust[other_index];
                                                (extent, margin_position_adjust[other_index])
                                            }
                                            GuiAlign::Center => {
                                                let extent = child_rect.desired_size[other_index]
                                                    - margin_size_adjust[other_index];
                                                (
                                                    extent,
                                                    (padding_adjusted_final_rect_size[other_index]
                                                        - extent)
                                                        * 0.5,
                                                )
                                            }
                                            GuiAlign::End => {
                                                let extent = child_rect.desired_size[other_index]
                                                    - margin_size_adjust[other_index];
                                                (
                                                    extent,
                                                    (padding_adjusted_final_rect_size[other_index]
                                                        - extent
                                                        - margin.bottom_and_right_margins()
                                                            [other_index]),
                                                )
                                            }
                                            GuiAlign::Stretch => {
                                                let extent = padding_adjusted_final_rect_size
                                                    [other_index]
                                                    - margin_size_adjust[other_index].clamp(
                                                        child_node.layout_attributes.min_size
                                                            [other_index],
                                                        child_node.layout_attributes.max_size
                                                            [other_index],
                                                    );
                                                (extent, margin_position_adjust[other_index])
                                            }
                                        };

                                    child_rect.final_position[flex_index] =
                                        cursor_position_coordinate
                                            + margin_position_adjust[flex_index];
                                    child_rect.final_position[other_index] =
                                        padding_adjusted_final_rect_position[other_index]
                                            + secondary_offset;
                                    child_rect.final_size[flex_index] =
                                        outer_target_extent - margin_size_adjust[flex_index];
                                    child_rect.final_size[other_index] = inner_secondary_extent;

                                    cursor_position_coordinate += outer_target_extent + gap;
                                }
                            }
                        }
                    }
                }
                ChildLayout::Grid {} => todo!(),
            }
        }
    }

    fn arrange_anchored(
        key: GuiNodeId,
        secondary_maps: &mut GuiContextSecondaryMaps,
        min_size: Vec2,
        max_size: Vec2,
        anchor_left: f32,
        anchor_top: f32,
        anchor_right: f32,
        anchor_bottom: f32,
        anchor_offset_left: f32,
        anchor_offset_top: f32,
        anchor_offset_right: f32,
        anchor_offset_bottom: f32,
        parent_position: Vec2,
        parent_size: Vec2,
    ) {
        let left_anchor = parent_position.x + (parent_size.x * anchor_left);
        let right_anchor = parent_position.x + (parent_size.x * anchor_right);
        let top_anchor = parent_position.y + (parent_size.y * anchor_top);
        let bottom_anchor = parent_position.y + (parent_size.y * anchor_bottom);

        let left_position = left_anchor + anchor_offset_left;
        let right_position = right_anchor + anchor_offset_right;
        let top_position = top_anchor + anchor_offset_top;
        let bottom_position = bottom_anchor + anchor_offset_bottom;

        let width = (right_position - left_position).clamp(min_size.x, max_size.x);
        let height = (bottom_position - top_position).clamp(min_size.y, max_size.y);

        if let Some(rect) = secondary_maps.gui_rects.get_mut(key) {
            rect.final_position = Vec2::new(left_position, top_position);
            rect.final_size = Vec2::new(width, height);
        }
    }
}

#[derive(Copy, Clone, Default)]
struct GuiRect {
    final_position: Vec2,
    final_size: Vec2,
    desired_size: Vec2,
}

impl GuiRect {
    fn contains_mouse(&self, logical_mouse: Vec2) -> bool {
        let min = self.final_position;
        let max = self.final_position + self.final_size;

        logical_mouse.x >= min.x
            && logical_mouse.x <= max.x
            && logical_mouse.y >= min.y
            && logical_mouse.y <= max.y
    }
}

pub struct DrawBatch {
    pub font_id: FontAtlasTextureId,
    pub texture_id: TextureId,
    pub instance_range: std::ops::Range<u32>,
}

pub struct RenderList {
    draw_batches: Vec<DrawBatch>,
    gui_element_vec_buffer: VecBuffer<GuiElementInstance>,
}

impl RenderList {
    fn clear(&mut self) {
        self.draw_batches.clear();
        self.gui_element_vec_buffer.clear();
    }

    fn push_quad(
        &mut self,
        font_texture_id: FontAtlasTextureId,
        texture_id: TextureId,
        instance: GuiElementInstance,
    ) {
        let start_index = self.gui_element_vec_buffer.len() as u32;
        self.gui_element_vec_buffer.push(instance);
        let end_index = start_index + 1;

        if let Some(last_batch) = self.draw_batches.last_mut() {
            if last_batch.font_id == font_texture_id && last_batch.texture_id == texture_id {
                last_batch.instance_range.end = end_index;
                return;
            }
        }

        self.draw_batches.push(DrawBatch {
            font_id: font_texture_id,
            texture_id: texture_id,
            instance_range: start_index..end_index,
        });
    }
}

pub struct GuiRenderer {
    gui_pipeline: wgpu::RenderPipeline,
    gui_tree_render_lists: SecondaryMap<GuiTreeId, RenderList>,
    gui_draw_order: Vec<GuiTreeId>,
    pub font_atlas_bind_groups: Vec<wgpu::BindGroup>,
}

impl GuiRenderer {
    pub fn new(
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
        screen_size_bind_group_layout: &wgpu::BindGroupLayout,
        texture_bind_group_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        Self {
            gui_pipeline: create_gui_pipeline(
                device,
                config,
                screen_size_bind_group_layout,
                texture_bind_group_layout,
            ),
            gui_tree_render_lists: SecondaryMap::new(),
            gui_draw_order: Vec::new(),
            font_atlas_bind_groups: Vec::new(),
        }
    }

    pub fn prepare_gui_render_instances(
        &mut self,
        gui_trees: &mut GuiTrees,
        gui_context: &mut GuiContext,
        render_engine: &RenderEngine,
    ) {
        let draw_order = gui_trees.draw_order.clone();

        for &gui_tree_key in &draw_order {
            if let Some(gui_tree) = gui_trees.get_tree_mut(gui_tree_key) {
                if gui_tree.render_dirty {
                    self.upload_gui_render_instance_to_gpu(
                        gui_tree_key,
                        gui_tree,
                        gui_context,
                        render_engine,
                    );
                    gui_tree.render_dirty = false;
                }
            }
        }

        // Remove any entries that no longer exist in the parent GuiTree SlotMap to clean up unused GPU Buffers
        self.gui_tree_render_lists
            .retain(|key, _| gui_trees.trees.contains_key(key));

        self.gui_draw_order = draw_order;
    }

    fn get_render_mode_for_font(font_id: FontAtlasTextureId, gui_context: &GuiContext) -> u32 {
        let font_spec = &gui_context.font_metrics[font_id.0 as usize];
        match font_spec.text_render_mode {
            font_renderer::TextRenderMode::Bitmap => 2,
            font_renderer::TextRenderMode::Sdf => 3,
        }
    }

    fn upload_gui_render_instance_to_gpu(
        &mut self,
        gui_tree_key: GuiTreeId,
        gui_tree: &GuiTree,
        gui_context: &GuiContext,
        render_engine: &RenderEngine,
    ) {
        let render_list =
            if let Some(render_list) = self.gui_tree_render_lists.get_mut(gui_tree_key) {
                render_list.clear();
                render_list
            } else {
                self.gui_tree_render_lists.insert(
                    gui_tree_key,
                    RenderList {
                        draw_batches: Vec::new(),
                        gui_element_vec_buffer: VecBuffer::new(
                            &render_engine.device,
                            "Gui Tree",
                            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        ),
                    },
                );
                self.gui_tree_render_lists.get_mut(gui_tree_key).unwrap()
            };

        // TODO: Add an optimization - during the traversal of the UI tree populate these with the first values encountered so that if the same font and texture are used the same time only one draw call is created
        let mut current_font_id = FontAtlasTextureId(0);
        let mut current_texture_id = TextureId(0);

        for &key in &gui_tree.order_cache {
            if let Some(node) = gui_context.nodes.get(key) {
                if let Some(final_rect) = gui_context.secondary_maps.gui_rects.get(key) {
                    match node.widget_type {
                        Widget::Label => {
                            if let Some(text_cache) = gui_context.secondary_maps.text_cache.get(key)
                                && let Some(label_props) =
                                    gui_context.secondary_maps.label_properties.get(key)
                            {
                                current_font_id = label_props.font_id;

                                let horizontal_position = match label_props.align_x {
                                    TextAlign::Start => final_rect.final_position.x,
                                    TextAlign::Center => {
                                        let half_text_size = text_cache.text_bounds.x / 2.0;
                                        let parent_half_x = final_rect.final_position.x
                                            + (final_rect.final_size.x / 2.0);
                                        parent_half_x - half_text_size
                                    }
                                    TextAlign::End => {
                                        let parent_right =
                                            final_rect.final_position.x + final_rect.final_size.x;
                                        parent_right - text_cache.text_bounds.x
                                    }
                                };

                                let vertical_position = match label_props.align_y {
                                    TextAlign::Start => final_rect.final_position.y,
                                    TextAlign::Center => {
                                        let half_text_size = text_cache.text_bounds.y / 2.0;
                                        let parent_half_y = final_rect.final_position.y
                                            + (final_rect.final_size.y / 2.0);
                                        parent_half_y - half_text_size
                                    }
                                    TextAlign::End => {
                                        let parent_bottom =
                                            final_rect.final_position.y + final_rect.final_size.y;
                                        parent_bottom - text_cache.text_bounds.y
                                    }
                                };

                                for glyph in &text_cache.shaped_glyphs {
                                    render_list.push_quad(
                                        label_props.font_id,
                                        current_texture_id,
                                        GuiElementInstance {
                                            position: Vec2::new(
                                                horizontal_position,
                                                vertical_position,
                                            ) + glyph.offset,
                                            size: glyph.size,
                                            uv_bounds: glyph.uv_bounds,
                                            fill_color: node.style_attributes.fill_color,
                                            border_color: node.style_attributes.border_color,
                                            corner_radii: node.style_attributes.corner_radii,
                                            border_width: node.style_attributes.border_width,
                                            mode: GuiRenderer::get_render_mode_for_font(
                                                label_props.font_id,
                                                gui_context,
                                            ),
                                            _padding: Default::default(),
                                        },
                                    );
                                }
                            }
                        }
                        Widget::Image => {
                            if let Some(image_props) =
                                gui_context.secondary_maps.image_properties.get(key)
                            {
                                current_texture_id = Self::generate_image_render_instances(
                                    image_props,
                                    final_rect,
                                    current_font_id,
                                    node.style_attributes,
                                    render_list,
                                );
                            }
                        }
                        Widget::Button => {
                            if let Some(image_props) =
                                gui_context.secondary_maps.image_properties.get(key)
                            {
                                current_texture_id = Self::generate_image_render_instances(
                                    image_props,
                                    final_rect,
                                    current_font_id,
                                    node.style_attributes,
                                    render_list,
                                );
                            } else {
                                render_list.push_quad(
                                    current_font_id,
                                    current_texture_id,
                                    GuiElementInstance {
                                        position: final_rect.final_position,
                                        size: final_rect.final_size,
                                        uv_bounds: Vec4::default(),
                                        fill_color: node.style_attributes.fill_color,
                                        border_color: node.style_attributes.border_color,
                                        corner_radii: node.style_attributes.corner_radii,
                                        border_width: node.style_attributes.border_width,
                                        mode: 0,
                                        _padding: Default::default(),
                                    },
                                );
                            }
                        }
                        _ => {
                            render_list.push_quad(
                                current_font_id,
                                current_texture_id,
                                GuiElementInstance {
                                    position: final_rect.final_position,
                                    size: final_rect.final_size,
                                    uv_bounds: Vec4::default(),
                                    fill_color: node.style_attributes.fill_color,
                                    border_color: node.style_attributes.border_color,
                                    corner_radii: node.style_attributes.corner_radii,
                                    border_width: node.style_attributes.border_width,
                                    mode: 0,
                                    _padding: Default::default(),
                                },
                            );
                        }
                    }
                }
            }
        }

        render_list
            .gui_element_vec_buffer
            .update_buffer_data(&render_engine.device, &render_engine.queue);
    }

    fn generate_image_render_instances(
        image_props: &ImageProperties,
        final_rect: &GuiRect,
        current_font_id: FontAtlasTextureId,
        style_attributes: GuiStyleAttributes,
        render_list: &mut RenderList,
    ) -> TextureId {
        let mut uv_bounds = image_props.uv_bounds;
        let mut position = final_rect.final_position;
        let mut size = final_rect.final_size;

        if image_props.source_size.x > 0.0
            && image_props.source_size.y > 0.0
            && final_rect.final_size.x > 0.0
            && final_rect.final_size.y > 0.0
        {
            let image_aspect_ratio = image_props.source_size.x / image_props.source_size.y;
            let rectangle_aspect_ratio = final_rect.final_size.x / final_rect.final_size.y;

            match image_props.image_fit {
                ImageFit::Stretch => {}
                ImageFit::Contain => {
                    // image is wider than the container: adjust height and center vertically
                    if image_aspect_ratio > rectangle_aspect_ratio {
                        let new_height = final_rect.final_size.x / image_aspect_ratio;
                        position.y += (final_rect.final_size.y - new_height) / 2.0;
                        size.y = new_height;
                    }
                    // image is taller than the container: adjust width and center horizontally
                    else {
                        let new_width = final_rect.final_size.y * image_aspect_ratio;
                        position.x += (final_rect.final_size.x - new_width) / 2.0;
                        size.x = new_width;
                    }
                }
                ImageFit::Cover => {
                    let u_middle = uv_bounds.xz().element_sum() / 2.0;
                    let v_middle = uv_bounds.yw().element_sum() / 2.0;
                    let u_half_size = (uv_bounds.z - uv_bounds.x) / 2.0;
                    let v_half_size = (uv_bounds.w - uv_bounds.y) / 2.0;

                    // image is wider than the container: crop left and right uvs
                    if image_aspect_ratio > rectangle_aspect_ratio {
                        let scale = rectangle_aspect_ratio / image_aspect_ratio;
                        uv_bounds.x = u_middle - u_half_size * scale;
                        uv_bounds.z = u_middle + u_half_size * scale;
                    }
                    // image is taller than the container: crop top and bottom uvs
                    else {
                        let scale = image_aspect_ratio / rectangle_aspect_ratio;
                        uv_bounds.y = v_middle - v_half_size * scale;
                        uv_bounds.w = v_middle + v_half_size * scale;
                    }
                }
                ImageFit::Original => {
                    position += (final_rect.final_position - image_props.source_size) / 2.0;
                    size = image_props.source_size;
                }
            };
        }

        if image_props.mirror_x {
            uv_bounds = uv_bounds.zyxw();
        }

        if image_props.mirror_y {
            uv_bounds = uv_bounds.xwzy();
        }

        render_list.push_quad(
            current_font_id,
            image_props.texture_id,
            GuiElementInstance {
                position,
                size,
                uv_bounds,
                fill_color: style_attributes.fill_color,
                border_color: style_attributes.border_color,
                corner_radii: style_attributes.corner_radii,
                border_width: style_attributes.border_width,
                mode: 1,
                _padding: Default::default(),
            },
        );

        image_props.texture_id
    }

    pub fn render(
        &self,
        render_pass: &mut wgpu::RenderPass,
        screen_size_bind_group: &wgpu::BindGroup,
        render_engine: &RenderEngine,
    ) {
        for &tree_key in &self.gui_draw_order {
            if let Some(render_list) = self.gui_tree_render_lists.get(tree_key) {
                render_pass.set_pipeline(&self.gui_pipeline);
                render_pass.set_vertex_buffer(
                    0,
                    render_list.gui_element_vec_buffer.get_buffer().slice(..),
                );
                render_pass.set_bind_group(0, screen_size_bind_group, &[]);

                for draw_batch in &render_list.draw_batches {
                    render_pass.set_bind_group(
                        1,
                        &self.font_atlas_bind_groups[draw_batch.font_id.0 as usize],
                        &[],
                    );
                    render_pass.set_bind_group(
                        2,
                        &render_engine.get_texture_bind_group(draw_batch.texture_id),
                        &[],
                    );
                    // There are 6 indices that need to be drawn
                    render_pass.draw(0..6, draw_batch.instance_range.clone());
                }
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct GuiStyleAttributes {
    pub fill_color: Vec4,
    pub border_color: Vec4,
    pub corner_radii: Vec4,
    pub border_width: f32,
}

#[derive(Clone, Copy)]
pub enum GuiAlign {
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Clone, Copy, Default)]
pub struct GuiEdges {
    pub top: f32,
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
}

impl GuiEdges {
    fn horizontal(&self) -> f32 {
        self.left + self.right
    }

    fn vertical(&self) -> f32 {
        self.top + self.bottom
    }

    fn size_adjustment(&self) -> Vec2 {
        Vec2::new(self.horizontal(), self.vertical())
    }

    fn position_adjustment(&self) -> Vec2 {
        Vec2::new(self.left, self.top)
    }

    fn bottom_and_right_margins(&self) -> Vec2 {
        Vec2::new(self.bottom, self.right)
    }
}

#[derive(Clone, Copy)]
pub struct GuiLayoutAttributes {
    pub position_mode: GuiPositionMode,
    pub child_layout: Option<ChildLayout>,
    pub min_size: Vec2,
    pub max_size: Vec2,
    pub padding: GuiEdges,
}

#[derive(Clone, Copy)]
pub enum FlexDirection {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy)]
pub enum ChildLayout {
    Stack {
        flex_direction: FlexDirection, // Horizontal or Vertical
        gap: f32,                      // Spacing between items
                                       //TODO Future Features
                                       //cross_gap: f32 spacing between wrapped lines (only applicable if wrap is true)
                                       //align: GuiAlign alignment with respect to the other axis
                                       //justify: ? The main axis justification (Start, Center, End, SpaceBetween)
                                       //wrap: bool Multi-line flow
    },
    Grid {
        //TODO
    },
}

#[derive(Clone, Copy)]
pub enum GuiPositionMode {
    Anchored {
        anchor_left: f32,
        anchor_top: f32,
        anchor_right: f32,
        anchor_bottom: f32,
        anchor_offset_left: f32,
        anchor_offset_top: f32,
        anchor_offset_right: f32,
        anchor_offset_bottom: f32,
    },
    Flow {
        grow: f32,
        align_self: GuiAlign,
        margin: GuiEdges,
    },
}

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct GuiElementInstance {
    pub position: Vec2,
    pub size: Vec2,
    pub uv_bounds: Vec4,
    pub fill_color: Vec4,
    pub border_color: Vec4,
    pub corner_radii: Vec4,
    pub border_width: f32,
    // 0 - Box, 1 - Image, 2 - Alpha Glyph Atlas, 3 - SDF Glyph Atlas
    pub mode: u32,
    pub _padding: [u32; 2],
}

impl GuiElementInstance {
    const ATTRIBUTES: [wgpu::VertexAttribute; 8] = vertex_attr_array![
        0 => Float32x2,
        1 => Float32x2,
        2 => Float32x4,
        3 => Float32x4,
        4 => Float32x4,
        5 => Float32x4,
        6 => Float32,
        7 => Uint32,
    ];

    fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

fn create_gui_pipeline(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    screen_size_bind_group_layout: &wgpu::BindGroupLayout,
    texture_bind_group_layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let pipeline_layout_descriptor = PipelineLayoutDescriptor {
        label: "GUI Pipeline",
        bind_group_layouts: vec![
            screen_size_bind_group_layout,
            texture_bind_group_layout,
            texture_bind_group_layout,
        ],
    };
    let shader_module = create_shader(
        device,
        "GUI Shader",
        include_str_from_project_path!("/res/shaders/gui.wgsl"),
    );
    let mut pipeline_descriptor =
        create_default_pipeline2d_descriptor(config, &pipeline_layout_descriptor, &shader_module);
    pipeline_descriptor.label = "Gui Pipeline";
    pipeline_descriptor.vertex = VertexState {
        module: &shader_module,
        entry_point: "vs_main",
        buffers: vec![GuiElementInstance::desc()],
    };

    let pipeline = create_render_pipeline_from_descriptor(device, pipeline_descriptor);
    pipeline
}
