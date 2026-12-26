//! Qué pantalla está a la vista.

/// El inicio, un workspace o todos los agentes. Son excluyentes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Home,
    /// El workspace número tanto.
    Desk(usize),
    /// Los agentes de todos los workspaces. Recuerda en cuál se estaba.
    Overview(Option<usize>),
}

impl Screen {
    /// El workspace en que está la persona. Ninguno, en el inicio.
    pub fn front(self) -> Option<usize> {
        match self {
            Self::Home => None,
            Self::Desk(index) => Some(index),
            Self::Overview(front) => front,
        }
    }

    pub fn is_overview(self) -> bool {
        matches!(self, Self::Overview(_))
    }

    /// Cambia de workspace sin salir de la vista de todos, si se está en ella.
    pub fn set_front(&mut self, front: Option<usize>) {
        *self = match (*self, front) {
            (Self::Overview(_), front) => Self::Overview(front),
            (_, Some(index)) => Self::Desk(index),
            (_, None) => Self::Home,
        };
    }

    /// Sale de la vista de todos hacia donde se estaba.
    pub fn leave_overview(&mut self) {
        *self = self.front().map_or(Self::Home, Self::Desk);
    }
}
