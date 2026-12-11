use crate::core::render_engine::{RenderEngine, gui::{GuiElement, GuiElementInstance, widgets::gui_rect::GuiRect}};

pub struct GuiVerticalBox {
    base_box_container: BoxContainer
}

impl GuiElement for GuiVerticalBox {

    fn get_children(&self) -> &[Box<dyn GuiElement>] {
        todo!()
    }

    fn generate_gui_element_instance(&self, parent_left: f32, parent_top: f32, parent_width: f32, parent_height: f32, render_engine: &RenderEngine) -> Vec<GuiElementInstance> {
        let mut elements = Vec::new();

        for element in &self.base_box_container.children {
            // Add logical coordinates of the container
        }

        if let Some(rect) = &self.base_box_container.rect {
            let mut rect_instance = rect.generate_gui_element_instance(parent_left, parent_top, parent_width, parent_height, render_engine);
            elements.append(&mut rect_instance);
        }

        elements
    }
}

pub struct GuiHorizontalBox {

}

struct BoxContainer {
    rect: Option<GuiRect>,
    children: Vec<Box<dyn GuiElement>>
}

impl BoxContainer {
    pub fn new() -> Self {
        Self {
            rect: None,
            children: Vec::new()
        }
    }

    pub fn add_child(mut self, child: Box<dyn GuiElement>) -> Self {
        self.children.push(child);
        self
    }

    pub fn add_children(mut self, children: Vec<Box<dyn GuiElement>>) -> Self {
        self.children.extend(children);
        self
    }
}