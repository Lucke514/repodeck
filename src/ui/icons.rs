//! Los íconos de la lámina «Iconografía», sobre una grilla de 16.

use std::time::Duration;

use eframe::egui::{
    Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo,
    accesskit::Role, epaint::CubicBezierShape, vec2,
};

use crate::ui::style;
use crate::ui::theme::colors;

const GRID: f32 = 16.0;
/// El contorno de una carpeta, cerrado.
const FOLDER: [(f32, f32); 7] = [
    (2.0, 13.0),
    (2.0, 3.5),
    (6.5, 3.5),
    (8.0, 5.5),
    (14.0, 5.5),
    (14.0, 13.0),
    (2.0, 13.0),
];
const LINE: f32 = 1.5;
/// Lado de un botón que solo tiene un ícono.
const BUTTON: f32 = 34.0;
/// Segundos que tarda «Trabajando» en dar una vuelta.
const TURN: f64 = 1.0;
/// Lo que se espera entre un cuadro y otro del giro, unos 30 por segundo: un agente puede trabajar
/// una hora.
const FRAME: Duration = Duration::from_millis(33);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Add,
    Close,
    Expand,
    /// Subir en una lista; para bajar va `Expand`.
    Raise,
    Back,
    Up,
    Down,
    History,
    Branch,
    Document,
    Terminal,
    /// Lo que cambió sin commit.
    Changes,
    /// Cambiar algo escrito, y quitarlo.
    Edit,
    Trash,
    /// Algo que no se pudo hacer.
    Alert,
    /// Una carpeta, y una por crear.
    Folder,
    NewFolder,
    More,
    Lock,
    /// Un repo sin clonar.
    NotCloned,
    /// Los estados de un agente.
    Waiting,
    Working,
    Ready,
    Error,
    Idle,
}

enum Part {
    Line(&'static [(f32, f32)]),
    Curve([(f32, f32); 4]),
    Circle(f32, f32, f32),
    Disc(f32, f32, f32),
    /// Centro, radio y de qué grado a cuál.
    Arc(f32, f32, f32, f32, f32),
}

impl Icon {
    fn parts(self) -> &'static [Part] {
        use Part::{Arc, Circle, Curve, Disc, Line};
        match self {
            Self::Add => &[
                Line(&[(8.0, 3.0), (8.0, 13.0)]),
                Line(&[(3.0, 8.0), (13.0, 8.0)]),
            ],
            Self::Close => &[
                Line(&[(4.0, 4.0), (12.0, 12.0)]),
                Line(&[(12.0, 4.0), (4.0, 12.0)]),
            ],
            Self::Expand => &[Line(&[(4.0, 6.0), (8.0, 10.0), (12.0, 6.0)])],
            Self::Raise => &[Line(&[(4.0, 10.0), (8.0, 6.0), (12.0, 10.0)])],
            Self::Back => &[Line(&[(10.0, 3.0), (5.0, 8.0), (10.0, 13.0)])],
            Self::Up => &[
                Line(&[(8.0, 13.0), (8.0, 3.0)]),
                Line(&[(4.0, 7.0), (8.0, 3.0), (12.0, 7.0)]),
            ],
            Self::Down => &[
                Line(&[(8.0, 3.0), (8.0, 13.0)]),
                Line(&[(4.0, 9.0), (8.0, 13.0), (12.0, 9.0)]),
            ],
            Self::History => &[
                Arc(8.0, 8.0, 5.5, 180.0, -150.0),
                Line(&[(3.2, 2.2), (3.2, 5.2), (6.2, 5.2)]),
                Line(&[(8.0, 5.0), (8.0, 8.2), (10.2, 9.6)]),
            ],
            Self::Branch => &[
                Circle(4.0, 3.5, 1.75),
                Circle(4.0, 12.5, 1.75),
                Circle(12.0, 5.0, 1.75),
                Line(&[(4.0, 5.25), (4.0, 10.75)]),
                Curve([(12.0, 6.75), (12.0, 9.75), (8.0, 8.95), (5.5, 11.25)]),
            ],
            Self::Document => &[
                Line(&[
                    (3.5, 1.75),
                    (9.5, 1.75),
                    (12.5, 4.75),
                    (12.5, 14.25),
                    (3.5, 14.25),
                    (3.5, 1.75),
                ]),
                Line(&[(6.0, 8.0), (10.0, 8.0)]),
                Line(&[(6.0, 11.0), (10.0, 11.0)]),
            ],
            Self::Terminal => &[
                Line(&[(2.5, 4.0), (6.5, 8.0), (2.5, 12.0)]),
                Line(&[(8.5, 12.0), (13.5, 12.0)]),
            ],
            Self::Changes => &[
                Line(&[(8.0, 2.5), (8.0, 8.5)]),
                Line(&[(5.0, 5.5), (11.0, 5.5)]),
                Line(&[(5.0, 13.0), (11.0, 13.0)]),
            ],
            Self::Edit => &[Line(&[
                (10.5, 2.5),
                (13.5, 5.5),
                (6.0, 13.0),
                (2.5, 13.5),
                (3.0, 10.0),
                (10.5, 2.5),
            ])],
            Self::Trash => &[
                Line(&[(2.5, 4.5), (13.5, 4.5)]),
                Line(&[(6.0, 4.5), (6.0, 3.0), (10.0, 3.0), (10.0, 4.5)]),
                Line(&[(4.0, 4.5), (4.7, 13.0), (11.3, 13.0), (12.0, 4.5)]),
            ],
            Self::Alert => &[
                Circle(8.0, 8.0, 6.25),
                Line(&[(8.0, 4.75), (8.0, 8.5)]),
                Line(&[(8.0, 10.6), (8.0, 11.6)]),
            ],
            Self::Folder => &[Line(&FOLDER)],
            Self::NewFolder => &[
                Line(&FOLDER),
                Line(&[(8.0, 7.5), (8.0, 11.0)]),
                Line(&[(6.25, 9.25), (9.75, 9.25)]),
            ],
            Self::More => &[
                Disc(3.0, 8.0, 1.25),
                Disc(8.0, 8.0, 1.25),
                Disc(13.0, 8.0, 1.25),
            ],
            Self::Lock => &[
                Line(&[
                    (3.0, 7.0),
                    (13.0, 7.0),
                    (13.0, 14.0),
                    (3.0, 14.0),
                    (3.0, 7.0),
                ]),
                Line(&[(5.0, 7.0), (5.0, 5.0)]),
                Arc(8.0, 5.0, 3.0, 180.0, 360.0),
                Line(&[(11.0, 5.0), (11.0, 7.0)]),
            ],
            Self::NotCloned => &[
                Arc(8.0, 8.0, 5.5, 0.0, 27.0),
                Arc(8.0, 8.0, 5.5, 54.0, 81.0),
                Arc(8.0, 8.0, 5.5, 108.0, 135.0),
                Arc(8.0, 8.0, 5.5, 162.0, 189.0),
                Arc(8.0, 8.0, 5.5, 216.0, 243.0),
                Arc(8.0, 8.0, 5.5, 270.0, 297.0),
                Arc(8.0, 8.0, 5.5, 324.0, 351.0),
            ],
            Self::Waiting => &[Disc(8.0, 8.0, 6.25)],
            Self::Working => &[Arc(8.0, 8.0, 5.5, 0.0, 260.0)],
            Self::Ready => &[Line(&[(3.0, 8.5), (6.5, 12.0), (13.0, 4.5)])],
            Self::Error => &[
                Circle(8.0, 8.0, 6.0),
                Line(&[(5.9, 5.9), (10.1, 10.1)]),
                Line(&[(10.1, 5.9), (5.9, 10.1)]),
            ],
            Self::Idle => &[Circle(8.0, 8.0, 5.5)],
        }
    }

    /// El color con que siempre va un estado; el resto toma el del texto.
    fn color(self) -> Color32 {
        match self {
            Self::Waiting => colors().accent,
            Self::Working => colors().busy,
            Self::Ready => colors().ok,
            Self::Error | Self::Alert => colors().error,
            _ => colors().text,
        }
    }

    /// Dibuja el ícono al centro de `rect`.
    pub fn paint(self, painter: &Painter, rect: Rect, color: Color32) {
        let origin = Rect::from_center_size(rect.center(), Vec2::splat(GRID)).min;
        let at = |(x, y): (f32, f32)| -> Pos2 { origin + vec2(x, y) };
        let stroke = Stroke::new(LINE, color);
        let turned = if self == Self::Working {
            turn(painter, Rect::from_min_size(origin, Vec2::splat(GRID)))
        } else {
            0.0
        };
        let line = |points: &[(f32, f32)], stroke| {
            painter.add(Shape::line(
                points.iter().copied().map(at).collect(),
                stroke,
            ));
        };
        for part in self.parts() {
            match *part {
                Part::Line(points) => line(points, stroke),
                Part::Curve(points) => {
                    painter.add(CubicBezierShape::from_points_stroke(
                        points.map(at),
                        false,
                        Color32::TRANSPARENT,
                        stroke,
                    ));
                }
                Part::Circle(x, y, radius) => {
                    painter.circle_stroke(at((x, y)), radius, stroke);
                }
                Part::Disc(x, y, radius) => {
                    painter.circle_filled(at((x, y)), radius, color);
                }
                Part::Arc(x, y, radius, from, to) => {
                    let points: Vec<_> = (0..=24)
                        .map(|step| {
                            let degrees = turned + from + (to - from) * step as f32 / 24.0;
                            let (sin, cos) = degrees.to_radians().sin_cos();
                            (x + radius * cos, y + radius * sin)
                        })
                        .collect();
                    line(&points, stroke);
                }
            }
        }
        if self == Self::Waiting {
            // La exclamación, calada sobre el disco.
            let stroke = Stroke::new(LINE, colors().on_accent);
            line(&[(8.0, 4.75), (8.0, 8.5)], stroke);
            line(&[(8.0, 10.6), (8.0, 11.6)], stroke);
        }
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(GRID), Sense::hover());
        self.paint(ui.painter(), rect, self.color());
        response
    }

    pub fn paint_state(self, painter: &Painter, rect: Rect) {
        self.paint(painter, rect, self.color());
    }

    /// Un botón con solo el ícono. `name` es lo que dice al pasar el puntero y a un lector de
    /// pantalla.
    pub fn button(self, ui: &mut Ui, name: &str) -> Response {
        self.sized_button(ui, name, BUTTON)
    }

    pub fn sized_button(self, ui: &mut Ui, name: &str, side: f32) -> Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
        if ui.is_rect_visible(rect) {
            let lit = response.hovered() || response.has_focus();
            if lit {
                ui.painter().rect_filled(rect, 6.0, colors().button);
            }
            style::focus_ring(ui, rect, &response);
            let color = if lit { colors().strong } else { self.color() };
            self.paint(ui.painter(), rect, color);
        }
        response.on_hover_text(name)
    }
}

/// Los grados que lleva girados «Trabajando». Pide el cuadro siguiente solo si `rect` está a la
/// vista.
fn turn(painter: &Painter, rect: Rect) -> f32 {
    let ctx = painter.ctx();
    if painter.is_visible() && painter.clip_rect().intersects(rect) {
        ctx.request_repaint_after(FRAME);
    }
    let time = ctx.input(|input| input.time);
    ((time / TURN).fract() * 360.0) as f32
}

#[cfg(test)]
mod tests {
    //! «Trabajando» gira con el tiempo y solo pide cuadros mientras se ve.

    use std::time::Duration;

    use eframe::egui::{self, Pos2, Shape, ViewportId};
    use egui_kittest::Harness;

    use super::Icon;

    /// Cuánto espera la ventana para dibujar el cuadro siguiente.
    fn delay(harness: &Harness<'_>) -> Duration {
        harness.output().viewport_output[&ViewportId::ROOT].repaint_delay
    }

    /// Dónde empieza el arco en el instante `time`.
    fn start_of_the_arc(harness: &mut Harness<'_>, time: f64) -> Pos2 {
        harness.input_mut().time = Some(time);
        harness.step();
        let found = harness
            .output()
            .shapes
            .iter()
            .find_map(|it| match &it.shape {
                Shape::Path(path) => path.points.first().copied(),
                _ => None,
            });
        found.expect("falta el arco")
    }

    #[test]
    fn the_working_arc_turns_once_a_second() {
        let mut harness = Harness::new_ui(|ui| {
            Icon::Working.show(ui);
        });
        let first = start_of_the_arc(&mut harness, 10.0);
        let quarter = start_of_the_arc(&mut harness, 10.25);
        assert!(first.distance(quarter) > 5.0, "{first:?} {quarter:?}");
        let turn = start_of_the_arc(&mut harness, 11.0);
        assert!(first.distance(turn) < 0.1, "{first:?} {turn:?}");
    }

    #[test]
    fn the_next_frame_is_asked_only_while_the_arc_is_seen() {
        let mut seen = Harness::new_ui(|ui| {
            Icon::Working.show(ui);
        });
        seen.run_steps(5);
        let asked = delay(&seen);
        assert!(
            asked > Duration::ZERO && asked <= Duration::from_millis(33),
            "{asked:?}"
        );

        let mut scrolled_away = Harness::new_ui(|ui| {
            egui::ScrollArea::vertical()
                .max_height(100.0)
                .show(ui, |ui| {
                    ui.add_space(1000.0);
                    Icon::Working.show(ui);
                });
        });
        scrolled_away.run_steps(5);
        assert_eq!(delay(&scrolled_away), Duration::MAX);

        let mut still = Harness::new_ui(|ui| {
            Icon::Ready.show(ui);
        });
        still.run_steps(5);
        assert_eq!(delay(&still), Duration::MAX);
    }
}
