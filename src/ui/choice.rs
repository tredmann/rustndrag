//! Knopfgruppen, in denen genau ein Knopf gilt.

use gpui::{ElementId, prelude::*, px};
use gpui_component::Selectable as _;
use gpui_component::button::{Button, ButtonGroup, ButtonVariants as _};

/// Jeder Knopf kommt mit der Angabe, ob er gilt.
pub(super) fn one_of(
    id: impl Into<ElementId>,
    buttons: impl IntoIterator<Item = (Button, bool)>,
) -> ButtonGroup {
    let buttons = buttons
        .into_iter()
        .enumerate()
        .map(|(index, (button, chosen))| {
            // `selected` allein hebt sich im dunklen Modus kaum ab.
            button
                .selected(chosen)
                .when(chosen, |button| button.primary())
                // Links zeichnet die Gruppe nur beim ersten Knopf eine Kante, sonst trennt
                // die graue des Nachbarn. Die eigene liegt genau darüber.
                .when(chosen && index > 0, |button| {
                    button.border_l_1().ml(px(-1.))
                })
        });
    ButtonGroup::new(id).outline().children(buttons)
}
