use super::*;

const AMBER: Color32 = Color32::from_rgb(207, 133, 5);
const SHELL: Color32 = Color32::from_rgb(255, 199, 0);
const LIGHT: Color32 = Color32::from_rgb(255, 226, 60);
const EDGE_LIGHT: Color32 = Color32::from_rgb(255, 241, 140);
const STEEL: Color32 = Color32::from_rgb(101, 121, 139);

impl Draw<'_> {
    /// Side view of a TT motor. The output axle and index turn as one rigid body.
    pub(super) fn tt_motor(&self, angle: f32) {
        let shadow = Color32::from_black_alpha(30);
        self.rect(26., 29., 104., 64., 10., shadow);
        self.rect(101., 18., 154., 88., 11., shadow);
        // Brush cap, tabs and metal can.
        for (y, color, mark) in [(37., COLORS[0], "+"), (75., DARK, "−")] {
            self.rect(5., y - 6., 27., 12., 3., AMBER);
            self.rect(6., y - 5., 25., 9., 2., GOLD);
            self.dot(10., y, 8., color);
            self.label(10., y + if y < 56. { -15. } else { 15. }, 14., color, mark);
        }
        self.rect(18., 26., 35., 60., 7., DARK);
        self.rect(20., 30., 18., 17., 4., STEEL);
        self.rect(21., 63., 19., 18., 4., Color32::from_rgb(15, 26, 38));
        self.rect(29., 22., 95., 68., 7., STEEL);
        for (y, h, c) in [
            (24., 62., Color32::from_rgb(156, 174, 189)),
            (26., 54., Color32::from_rgb(192, 206, 216)),
            (31., 38., Color32::from_rgb(216, 226, 235)),
            (36., 20., Color32::from_rgb(230, 238, 245)),
            (39., 8., WHITE),
        ] {
            self.rect(31., y, 90., h, 3., c);
        }
        for y in [29., 72.] {
            self.rect(55., y, 19., 10., 4., STEEL);
            self.rect(56., y, 17., 7., 3., DARK);
        }
        self.rect(34., 24., 3., 62., 1., SILVER);
        self.line(37., 27., 37., 82., 1., WHITE);
        self.rect(84., 21., 12., 70., 3., DARK);
        self.rect(85., 26., 10., 29., 1., STEEL);
        self.rect(86., 35., 8., 9., 1., EDGE);
        // Moulded case rim, mounting ears, locating holes and hinge line.
        for y in [1., 83.] {
            self.rect(112., y, 38., 28., 5., AMBER);
            self.rect(114., y + 1., 34., 24., 4., SHELL);
            self.line(117., y + 3., 145., y + 3., 2., EDGE_LIGHT);
        }
        self.rect(100., 11., 154., 90., 10., AMBER);
        self.rect(101., 12., 151., 86., 9., SHELL);
        self.rect(103., 13., 147., 78., 8., LIGHT);
        self.rect(107., 17., 140., 69., 6., SHELL);
        self.rect(110., 21., 134., 60., 5., Color32::from_rgb(255, 212, 15));
        self.line(112., 14., 241., 14., 2., EDGE_LIGHT);
        self.line(112., 92., 242., 92., 1.6, Color32::from_rgb(239, 162, 0));
        self.line(151., 15., 151., 95., 2., AMBER);
        self.line(154., 15., 154., 91., 1.6, EDGE_LIGHT);
        for y in [15., 97.] {
            self.dot(131., y, 12., SHELL);
            self.dot(131., y, 9., EDGE_LIGHT);
            self.dot(131., y - 1., 8.5, AMBER);
            self.dot(131., y - 1., 5., DARK);
            self.dot(131., y, 3.8, WHITE);
        }
        for (x, y) in [
            (119., 53.),
            (168., 28.),
            (168., 82.),
            (239., 27.),
            (239., 84.),
        ] {
            self.dot(x, y, 7., AMBER);
            self.dot(x, y, 5.4, STEEL);
            self.dot(x, y - 1., 4.7, SILVER);
            self.line(x - 2.7, y - 1., x + 2.7, y - 1., 1.35, DARK);
            self.line(x, y - 3.7, x, y + 1.7, 1.35, DARK);
        }
        self.label(137., 54., 12., Color32::from_rgb(153, 89, 0), "TT");
        self.dot(208., 58., 33., AMBER);
        self.dot(208., 55., 33., EDGE_LIGHT);
        self.dot(208., 55., 30., SHELL);
        self.dot(208., 55., 25., AMBER);
        self.dot(208., 55., 23., STEEL);
        self.dot(208., 55., 20., SILVER);
        self.dot(208., 55., 18., WHITE);
        // Two flats on the shaft, a recessed centre and one offset blue index.
        let (sin, cos) = angle.sin_cos();
        let at = |x: f32, y: f32| self.xy(208. + cos * x - sin * y, 55. + sin * x + cos * y);
        let shaft = [
            (-11., -8.),
            (-8., -12.),
            (-4., -14.),
            (4., -14.),
            (8., -12.),
            (11., -8.),
            (11., 8.),
            (8., 12.),
            (4., 14.),
            (-4., 14.),
            (-8., 12.),
            (-11., 8.),
        ];
        self.p.add(Shape::convex_polygon(
            shaft.map(|(x, y)| at(x, y)).to_vec(),
            Color32::from_rgb(242, 247, 252),
            Stroke::new(1.7 * self.s, STEEL),
        ));
        self.dot(208., 55., 5.3, EDGE);
        self.dot(208., 55., 3.7, DARK);
        self.p
            .line_segment([at(0., -7.), at(0., -12.)], Stroke::new(4.2 * self.s, BLUE));
    }
}
