//! Form fields: what they are, and what goes in them.

use crate::navigate::Reader;
use crate::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind { Text, Check, Radio, Button, List, Combo, Signature }

/// Names a field for [`crate::Document::set_field`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldId(pub(crate) u32);

/// One place on a page where a field shows. A field may have more than one, such as a group of radio buttons.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// `None` for a field that cannot be changed.
    pub id: Option<FieldId>,
    /// The names of the field and of those it is part of, with dots between them.
    pub name: String,
    /// What to call it in front of a reader; often empty.
    pub label: String,
    pub kind: FieldKind,
    /// In points on the page as shown, from its top left corner.
    pub area: Rect,
    /// The text; for a choice what it shows; for a button the name of its state.
    pub value: String,
    /// Whether a check box or radio button is on.
    pub on: bool,
    /// What a choice offers. For a check box or radio button, the name of the state it is on in.
    pub options: Vec<String>,
    /// The rows of `options` picked in a choice.
    pub picked: Vec<usize>,
    pub read_only: bool,
    pub required: bool,
    pub multiline: bool,
    pub password: bool,
    /// A list that takes more than one row.
    pub several: bool,
    /// A drop-down list that also takes other text.
    pub editable: bool,
    /// The most characters a text field takes.
    pub limit: Option<usize>,
}

/// What to put in a field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    Text(String),
    /// Checks a box or picks a radio button, or takes that back.
    On(bool),
    /// Rows of a list, counted from 0.
    Picked(Vec<usize>),
}

impl Reader<'_> {
    pub fn fields(&mut self) -> Option<Vec<Field>> {
        self.list(|r| {
            let id = r.u32()?;
            let kind = match r.u8()? {
                0 => FieldKind::Text,
                1 => FieldKind::Check,
                2 => FieldKind::Radio,
                3 => FieldKind::Button,
                4 => FieldKind::List,
                5 => FieldKind::Combo,
                6 => FieldKind::Signature,
                _ => return None,
            };
            let flags = r.u8()?;
            let has = |bit: u8| flags & bit != 0;
            let area = r.rect()?;
            let limit = r.u32()? as usize;
            Some(Field {
                id: (id != 0).then_some(FieldId(id)),
                name: r.string()?,
                label: r.string()?,
                kind,
                area,
                value: r.string()?,
                on: has(1),
                options: r.list(Reader::string)?,
                picked: r.list(|r| Some(r.u32()? as usize))?,
                read_only: has(2),
                required: has(4),
                multiline: has(8),
                password: has(16),
                several: has(32),
                editable: has(64),
                limit: (limit != 0).then_some(limit),
            })
        })
    }
}
