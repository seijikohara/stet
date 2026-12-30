//! The one way in which a command waits for the documents.

use gpui_kit::{Context, Entity, Window};

use super::Tab;

/// Writes documents, and then calls `then`. Its second argument tells whether the disk
/// has the complete text of all documents.
///
/// The app looks for unsaved text and calls `then` in one step. The user can therefore
/// type during a write, and the command still does not lose a letter.
pub fn after_save<T: 'static>(
    tabs: Vec<Entity<Tab>>,
    window: &Window,
    cx: &Context<T>,
    then: impl FnOnce(&mut T, bool, &mut Window, &mut Context<T>) + 'static,
) {
    cx.spawn_in(window, async move |this, cx| {
        let mut then = Some(then);
        let mut is_saved = true;
        loop {
            // The window can be closed.
            let Ok(saving) = this.update_in(cx, |this, window, cx| {
                let is_unsaved = |tab: &&Entity<Tab>| tab.read(cx).is_unsaved(cx);
                let unsaved: Vec<_> = tabs.iter().filter(is_unsaved).collect();
                if !is_saved || unsaved.is_empty() {
                    if let Some(then) = then.take() {
                        then(this, is_saved, window, cx);
                    }
                    return Vec::new();
                }
                let saving = unsaved.into_iter().map(|tab| tab.update(cx, Tab::saved));
                saving.collect()
            }) else {
                return;
            };
            if saving.is_empty() {
                return;
            }
            for result in saving {
                is_saved &= result.await.unwrap_or(false);
            }
        }
    })
    .detach();
}
