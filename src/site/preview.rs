//! The saved image can only cover the first, still-loading Home page.
use super::{BACKGROUND, SLOW_START_SECONDS, TEXT, action, login};
use nsh_core::{element::ImageSrc, prelude::*};

#[derive(Clone, Copy)]
pub(super) struct Preview {
    pending: Stored<bool>,
    image: Signal<Option<ImageSrc>>,
}

impl Preview {
    pub(super) fn start(initial: &str) -> Self {
        let preview = Self {
            pending: stored(initial == login::HOME),
            image: signal(None),
        };
        #[cfg(any(target_os = "android", test))]
        if preview.pending.get() {
            spawn(async move {
                #[cfg(target_os = "android")]
                let saved = super::android::preview::load().await;
                #[cfg(all(test, not(target_os = "android")))]
                let saved = super::tests::saved_preview();
                if preview.pending.get() && login::saved() && keyboard_height().0 == 0. {
                    preview.image.set(saved);
                }
            });
        }
        preview
    }

    pub(super) fn dismiss(self) {
        if self.pending.replace(false) {
            self.image.set(None);
        }
    }

    pub(super) fn showing(self) -> bool {
        self.image.get().is_some()
    }

    pub(super) fn overlay(
        self,
        waiting: Signal<Option<u8>>,
        reload: impl Fn() + Copy + 'static,
    ) -> impl IntoElement {
        let slow = move || waiting.get() == Some(SLOW_START_SECONDS);
        dynamic(move || {
            self.image.get().map(|src| {
                view()
                    .absolute()
                    .inset_0()
                    .bg(BACKGROUND)
                    .child(
                        image(src)
                            .w_full()
                            .h_full()
                            .accessibility_elements_hidden(true),
                    )
                    .child(
                        view()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .bg(BACKGROUND)
                            .flex_row()
                            .items_center()
                            .px_4()
                            .child(
                                text(move || {
                                    if slow() {
                                        "Saved Home"
                                    } else {
                                        "Saved Home · Updating…"
                                    }
                                })
                                .text_color(TEXT)
                                .flex_1(),
                            )
                            .child(when(slow, move || action("Reload", reload).mr_4()))
                            .child(action("Show live", move || self.dismiss())),
                    )
            })
        })
    }
}
