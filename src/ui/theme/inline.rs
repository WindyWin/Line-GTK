//! Pango attributes and TextBuffer tags need to follow CSS palette changes too.
use gtk::prelude::*;

pub(super) enum InlineText {
    Label(gtk::glib::WeakRef<gtk::Label>, gtk::pango::AttrList),
    Tag(
        gtk::glib::WeakRef<gtk::TextTag>,
        gtk::glib::WeakRef<gtk::Widget>,
    ),
}
impl InlineText {
    pub fn alive(&self) -> bool {
        match self {
            Self::Label(weak, _) => weak.upgrade().is_some(),
            Self::Tag(weak, _) => weak.upgrade().is_some(),
        }
    }
    #[allow(deprecated)] // GTK 4.14 has no replacement for named-color lookup.
    pub fn refresh(&self, custom: bool) -> bool {
        match self {
            Self::Label(weak, original) => {
                let Some(label) = weak.upgrade() else {
                    return false;
                };
                let attrs = original.copy().unwrap_or_default();
                if custom {
                    let _ = attrs.filter(|attr| attr.type_() == gtk::pango::AttrType::Foreground);
                }
                label.set_attributes(Some(&attrs));
            }
            Self::Tag(weak, widget) => {
                let (Some(tag), Some(widget)) = (weak.upgrade(), widget.upgrade()) else {
                    return false;
                };
                if custom {
                    tag.set_property("foreground-set", false);
                } else {
                    tag.set_foreground_rgba(Some(
                        &widget
                            .style_context()
                            .lookup_color("accent_color")
                            .unwrap_or_else(|| widget.color()),
                    ));
                }
            }
        }
        true
    }
}
