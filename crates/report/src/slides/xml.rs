//! The few pieces of Office Open XML that the slides are made of. Lengths are in points here, and
//! in EMU in the file.

use std::fmt::Write as _;

pub(super) const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
pub(super) const NAMES: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
     xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
     xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
pub(super) const RELATIONS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const EMU: u32 = 12_700;

/// Also without the characters that XML can't hold at all.
pub(super) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' => out.push(' '),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

/// A colour of the theme.
#[derive(Clone, Copy, Debug)]
pub(super) enum Ink {
    Text,
    Paper,
    Lead,
    Head,
    Over,
    Band,
    Muted,
}

impl Ink {
    pub fn fill(self) -> String {
        let name = match self {
            Self::Text => "tx1",
            Self::Paper => "bg1",
            Self::Lead => "accent1",
            Self::Head => "accent2",
            Self::Over => "accent3",
            Self::Band => "accent4",
            Self::Muted => "accent5",
        };
        format!("<a:solidFill><a:schemeClr val=\"{name}\"/></a:solidFill>")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    /// `tag` is `a:xfrm`, or `p:xfrm` around a table or a chart.
    pub fn place(self, tag: &str) -> String {
        let [x, y, width, height] = [self.x, self.y, self.width, self.height].map(|it| it * EMU);
        format!(
            "<{tag}><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{width}\" cy=\"{height}\"/></{tag}>"
        )
    }

    /// The biggest one inside with these proportions, in its middle.
    pub fn fit(self, width: u32, height: u32) -> Self {
        let (w, h) = (u64::from(width.max(1)), u64::from(height.max(1)));
        let (own_w, own_h) = (u64::from(self.width), u64::from(self.height));
        let (wide, high) = if w * own_h > own_w * h {
            (own_w, own_w * h / w)
        } else {
            (own_h * w / h, own_h)
        };
        let small = |it: u64| u32::try_from(it).unwrap_or(u32::MAX).max(1);
        let (wide, high) = (small(wide), small(high));
        Self {
            x: self.x + (self.width - wide) / 2,
            y: self.y + (self.height - high) / 2,
            width: wide,
            height: high,
        }
    }
}

/// How letters look where the slide doesn't take it from its layout.
#[derive(Clone, Copy, Debug)]
pub(super) struct Look {
    /// In points.
    pub size: u32,
    pub is_bold: bool,
    pub ink: Ink,
}

impl Look {
    pub fn run(self, text: &str) -> String {
        let Self { size, is_bold, ink } = self;
        format!(
            "<a:r><a:rPr lang=\"en-US\" sz=\"{}\" b=\"{}\" dirty=\"0\">{}</a:rPr><a:t>{}</a:t></a:r>",
            size * 100,
            u8::from(is_bold),
            ink.fill(),
            escaped(text)
        )
    }
}

/// One paragraph for each line, as the layout says.
pub(super) fn paragraphs(lines: &[String]) -> String {
    let mut out = String::new();
    for line in lines {
        let _ = write!(
            out,
            "<a:p><a:r><a:rPr lang=\"en-US\" dirty=\"0\"/><a:t>{}</a:t></a:r></a:p>",
            escaped(line)
        );
    }
    if out.is_empty() {
        out.push_str("<a:p><a:endParaRPr lang=\"en-US\"/></a:p>");
    }
    out
}

/// A field of the layout, filled. `area` only where it stands somewhere else.
pub(super) fn field(
    id: u32,
    name: &str,
    kind: &str,
    area: Option<Area>,
    lines: &[String],
) -> String {
    let place = area.map(|it| it.place("a:xfrm")).unwrap_or_default();
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/>\
         </p:cNvSpPr><p:nvPr><p:ph {kind}/></p:nvPr></p:nvSpPr><p:spPr>{place}</p:spPr>\
         <p:txBody><a:bodyPr/><a:lstStyle/>{}</p:txBody></p:sp>",
        paragraphs(lines)
    )
}

/// Text of its own, one paragraph for each.
pub(super) fn label(id: u32, name: &str, area: Area, lines: &[(Look, &str)]) -> String {
    let lines = lines
        .iter()
        .map(|(look, text)| format!("<a:p>{}</a:p>", look.run(text)));
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/>\
         </p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>\
         <p:txBody><a:bodyPr wrap=\"square\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\"/>\
         <a:lstStyle/>{}</p:txBody></p:sp>",
        area.place("a:xfrm"),
        lines.collect::<String>()
    )
}

/// The rest of a graphic frame, around a table or a chart.
pub(super) fn frame(
    id: u32,
    name: &str,
    about: &str,
    area: Area,
    kind: &str,
    inside: &str,
) -> String {
    format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{id}\" name=\"{name}\" descr=\"{}\"/>\
         <p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/>\
         </p:nvGraphicFramePr>{}<a:graphic><a:graphicData \
         uri=\"http://schemas.openxmlformats.org/drawingml/2006/{kind}\">{inside}</a:graphicData>\
         </a:graphic></p:graphicFrame>",
        escaped(about),
        area.place("p:xfrm")
    )
}

pub(super) fn picture(id: u32, relation: &str, about: &str, area: Area) -> String {
    format!(
        "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"Picture\" descr=\"{}\"/><p:cNvPicPr>\
         <a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill>\
         <a:blip r:embed=\"{relation}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>",
        escaped(about),
        area.place("a:xfrm")
    )
}

/// The parts that another one points at, as `(id, kind, target)`.
pub(super) fn relations(all: &[(String, &str, String)]) -> String {
    let mut out = format!(
        "{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">"
    );
    for (id, kind, target) in all {
        let _ = write!(
            out,
            "<Relationship Id=\"{id}\" Type=\"{RELATIONS}/{kind}\" Target=\"{target}\"/>"
        );
    }
    out + "</Relationships>"
}

#[cfg(test)]
mod tests {
    use super::{Area, escaped};

    #[test]
    fn a_picture_keeps_its_proportions() {
        let area = Area {
            x: 10,
            y: 20,
            width: 400,
            height: 300,
        };
        let wide = area.fit(800, 200);
        assert_eq!(
            (wide.x, wide.y, wide.width, wide.height),
            (10, 120, 400, 100)
        );
        let high = area.fit(100, 300);
        assert_eq!(
            (high.x, high.y, high.width, high.height),
            (160, 20, 100, 300)
        );
    }

    #[test]
    fn text_is_never_markup() {
        assert_eq!(
            escaped("<a & \"b\">\u{0}\n"),
            "&lt;a &amp; &quot;b&quot;&gt; "
        );
    }
}
