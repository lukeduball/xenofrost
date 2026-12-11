use glam::{Vec2, Vec3};

use crate::core::render_engine::{RenderEngine, gui::{GuiElement, GuiElementInstance, GuiLayoutAttributes}};

pub struct GuiRect {
    attributes: GuiLayoutAttributes,
    color: Vec3,
    children: Vec<Box<dyn GuiElement>>,
}

impl GuiElement for GuiRect {

    fn get_children(&self) -> &[Box<dyn GuiElement>] {
        self.children.as_slice()
    }

    fn generate_gui_element_instance(&self, parent_left: f32, parent_top: f32, parent_width: f32, parent_height: f32, render_engine: &RenderEngine) -> Vec<GuiElementInstance> {
        let (position, size) = self.attributes.calculate_position_and_size(Vec2::new(parent_left, parent_top), Vec2::new(parent_width, parent_height));

        vec![GuiElementInstance { 
            position: render_engine.convert_coordinates_to_view_space(position), 
            size: render_engine.convert_extents_to_view_space(size), 
            color: self.color 
        }]
    }
}

impl GuiRect {
    pub fn new(layout_attributes: GuiLayoutAttributes, color: Vec3) -> Self {
        
        Self {
            attributes: layout_attributes,
            color,
            children: Vec::new()
        }
    }
}