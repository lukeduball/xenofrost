use glam::{Vec2, Vec3};

use crate::core::render_engine::{RenderEngine, gui::{GuiElement, GuiElementInstance, GuiLayoutAttributes}};

pub struct GuiVerticalBox {
    pub base_box_container: BoxContainer
}

impl GuiElement for GuiVerticalBox {

    fn get_children(&self) -> &[Box<dyn GuiElement>] {
        todo!()
    }

    fn generate_gui_element_instance(&self, parent_left: f32, parent_top: f32, parent_width: f32, parent_height: f32, render_engine: &RenderEngine) -> Vec<GuiElementInstance> {
        let mut elements = Vec::new();

        let (position, size) = self.base_box_container.attributes.calculate_position_and_size(Vec2::new(parent_left, parent_top), Vec2::new(parent_width, parent_height));

        if let Some(color) = &self.base_box_container.color {
            elements.push(GuiElementInstance { 
                position: render_engine.convert_coordinates_to_view_space(position), 
                size: render_engine.convert_extents_to_view_space(size), 
                color: *color 
            });
        }
        
        let individual_height = size.y / (self.base_box_container.children.len() as f32);

        for (index, element) in self.base_box_container.children.iter().enumerate() {
            let item_top = position.y + (individual_height * (index as f32));

            elements.append(&mut element.generate_gui_element_instance(position.x, item_top, size.x, individual_height, render_engine));
        }

        elements
    }
}

pub struct GuiHorizontalBox {

}

pub struct BoxContainer {
    pub attributes: GuiLayoutAttributes,
    pub color: Option<Vec3>,
    pub children: Vec<Box<dyn GuiElement>>
}

impl BoxContainer {
    pub fn new(attributes: GuiLayoutAttributes) -> Self {
        Self {
            attributes,
            color: None,
            children: Vec::new()
        }
    }

    pub fn add_child(&mut self, child: Box<dyn GuiElement>) {
        self.children.push(child);
    }

    pub fn add_children(&mut self, children: Vec<Box<dyn GuiElement>>) {
        self.children.extend(children);
    }
}