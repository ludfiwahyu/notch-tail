//! Komponen UI yang isi, tata letak, dan kelakuannya sama di semua platform. Aplikasinya hanya
//! menyediakan alat gambarnya lewat `Painter`, serta meneruskan mouse dan keyboard.

pub mod button;
pub mod painter;
pub mod picker;
pub mod press;
pub mod scroller;
pub mod sheet;
pub mod switch;
pub mod title_bar;

/// Tombol keyboard yang dipakai komponen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    /// Tab.
    Next,
    /// Tab bersama Shift.
    Previous,
    Enter,
    Space,
    Escape,
}
