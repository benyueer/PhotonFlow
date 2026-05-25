pub struct ViewportState {
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
}

impl ViewportState {
    pub fn new() -> Self {
        Self {
            pan_x: 0.0,
            pan_y: 0.0,
            zoom: 1.0,
        }
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.pan_x += dx;
        self.pan_y += dy;
    }

    pub fn zoom(&mut self, delta: f32, center_x: f32, center_y: f32) {
        let old_zoom = self.zoom;
        self.zoom = (self.zoom * (1.0 + delta)).clamp(0.1, 10.0);

        let zoom_ratio = self.zoom / old_zoom;
        self.pan_x = center_x - (center_x - self.pan_x) * zoom_ratio;
        self.pan_y = center_y - (center_y - self.pan_y) * zoom_ratio;
    }

    pub fn screen_to_image(&self, screen_x: f32, screen_y: f32) -> (f32, f32) {
        (
            (screen_x - self.pan_x) / self.zoom,
            (screen_y - self.pan_y) / self.zoom,
        )
    }

    pub fn image_to_screen(&self, img_x: f32, img_y: f32) -> (f32, f32) {
        (
            img_x * self.zoom + self.pan_x,
            img_y * self.zoom + self.pan_y,
        )
    }
}
