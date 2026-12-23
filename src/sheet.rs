//! Sprite sheets on a grid, with the JSON that Aseprite writes and game engines read,
//! and animated GIFs to look at.

use crate::{Animation, Document, Error, ErrorCode, Image, Limits, Result, json};

/// A sheet of equal cells, one row for each animation or sprite.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sheet {
    pub image: Image,
    pub cell: (u32, u32),
    /// Each row's name, whether it loops, and the ticks of its frames.
    pub rows: Vec<(String, bool, Vec<u32>)>,
}

impl Sheet {
    /// The frames and tags in Aseprite's JSON array format, for the sheet saved as
    /// `file`. Durations are in milliseconds.
    pub fn to_json(&self, file: &str) -> String {
        let (w, h) = self.cell;
        let (mut frames, mut tags) = (Vec::new(), Vec::new());
        for (r, (name, _, ticks)) in self.rows.iter().enumerate() {
            let from = frames.len();
            for (c, &t) in ticks.iter().enumerate() {
                let rect = format!(
                    "{{\"x\":{},\"y\":{},\"w\":{w},\"h\":{h}}}",
                    c as u32 * w,
                    r as u32 * h
                );
                frames.push(format!(
                    "{{\"filename\":{},\"frame\":{rect},\"rotated\":false,\"trimmed\":false,\
                     \"spriteSourceSize\":{{\"x\":0,\"y\":0,\"w\":{w},\"h\":{h}}},\
                     \"sourceSize\":{{\"w\":{w},\"h\":{h}}},\"duration\":{}}}",
                    json::quote(&format!("{name} {c}")),
                    (t as u64 * 1000 + 30) / 60
                ));
            }
            tags.push(format!(
                "{{\"name\":{},\"from\":{from},\"to\":{},\"direction\":\"forward\"}}",
                json::quote(name),
                frames.len() - 1
            ));
        }
        format!(
            "{{\"frames\":[{}],\"meta\":{{\"app\":\"spritebox\",\"image\":{},\
             \"format\":\"RGBA8888\",\"size\":{{\"w\":{},\"h\":{}}},\"scale\":\"1\",\
             \"frameTags\":[{}]}}}}\n",
            frames.join(","),
            json::quote(file),
            self.image.width(),
            self.image.height(),
            tags.join(",")
        )
    }
}

impl Document {
    /// The images of an animation's frames, flips applied, and their ticks.
    pub(crate) fn frames_of(&self, animation: &Animation) -> Vec<(Image, u32)> {
        animation
            .frames()
            .iter()
            .filter_map(|f| {
                let mut sprite = self.sprite(f.sprite())?.clone();
                if f.flip_x() {
                    sprite = sprite.flip_x();
                }
                if f.flip_y() {
                    sprite = sprite.flip_y();
                }
                Some((sprite.render(), f.ticks()))
            })
            .collect()
    }

    fn named_frames(&self, name: &str) -> Result<(bool, Vec<(Image, u32)>)> {
        if let Some(a) = self.animation(name) {
            return Ok((a.looping(), self.frames_of(a)));
        }
        if let Some(s) = self.sprite(name) {
            return Ok((false, vec![(s.render(), 6)]));
        }
        Err(Error::new(
            ErrorCode::UnknownName,
            format!("The file has no sprite or animation `{name}`"),
        ))
    }

    /// Lays out animations and sprites, all the animations when `names` is empty, one
    /// a row, in cells as large as the largest frame. Smaller frames stand on the
    /// middle of their cell's bottom edge.
    pub fn sheet(&self, names: &[String], limits: &Limits) -> Result<Sheet> {
        let names: Vec<&str> = if names.is_empty() {
            self.animations.iter().map(|a| a.name()).collect()
        } else {
            names.iter().map(String::as_str).collect()
        };
        if names.is_empty() {
            return Err(Error::invalid("The file has no animations to lay out"));
        }
        let mut rows = Vec::new();
        for name in names {
            let (looping, frames) = self.named_frames(name)?;
            rows.push((name.to_owned(), looping, frames));
        }
        let images = || rows.iter().flat_map(|(_, _, f)| f.iter().map(|(i, _)| i));
        let w = images().map(Image::width).max().unwrap_or(1);
        let h = images().map(Image::height).max().unwrap_or(1);
        let columns = rows.iter().map(|(_, _, f)| f.len()).max().unwrap_or(1) as u32;
        let size = (columns.checked_mul(w), (rows.len() as u32).checked_mul(h));
        let (Some(width), Some(height)) = size else {
            return Err(Error::limit("The sheet is too large"));
        };
        let mut image = Image::new_with(width, height, limits)?;
        for (r, (_, _, frames)) in rows.iter().enumerate() {
            for (c, (frame, _)) in frames.iter().enumerate() {
                let x = c as u32 * w + (w - frame.width()) / 2;
                let y = r as u32 * h + (h - frame.height());
                image.copy_from(frame, x as i64, y as i64);
            }
        }
        Ok(Sheet {
            image,
            cell: (w, h),
            rows: rows
                .into_iter()
                .map(|(n, l, f)| (n, l, f.into_iter().map(|(_, t)| t).collect()))
                .collect(),
        })
    }

    /// An animation as a GIF file, each pixel enlarged `scale` times, on a transparent
    /// background. Pixels less than half opaque are left out.
    pub fn gif(&self, name: &str, scale: u32, limits: &Limits) -> Result<Vec<u8>> {
        let (looping, frames) = self.named_frames(name)?;
        let mut large = Vec::new();
        for (image, ticks) in frames {
            large.push((image.scaled_with(scale, limits)?, ticks));
        }
        // Wide and tall frames share a canvas larger than any of them.
        let width = large.iter().map(|(i, _)| i.width()).max().unwrap_or(1);
        let height = large.iter().map(|(i, _)| i.height()).max().unwrap_or(1);
        limits.check_image(width, height)?;
        encode_gif(&large, looping)
    }
}

fn encode_gif(frames: &[(Image, u32)], looping: bool) -> Result<Vec<u8>> {
    let width = frames.iter().map(|(i, _)| i.width()).max().unwrap_or(1);
    let height = frames.iter().map(|(i, _)| i.height()).max().unwrap_or(1);
    let (Ok(w), Ok(h)) = (u16::try_from(width), u16::try_from(height)) else {
        return Err(Error::limit("A GIF is at most 65535 pixels a side"));
    };
    // Color 0 is the transparent one.
    let mut colors: Vec<[u8; 3]> = vec![[0; 3]];
    let mut index = std::collections::HashMap::new();
    let mut grids = Vec::new();
    for (image, _) in frames {
        // Frames stand on the middle of the bottom edge, as in a sheet.
        let (dx, dy) = ((width - image.width()) / 2, height - image.height());
        let mut grid = vec![0u8; width as usize * height as usize];
        for y in 0..image.height() {
            for x in 0..image.width() {
                let Some(c) = image.pixel(x, y).filter(|c| c.a >= 128) else {
                    continue;
                };
                let rgb = [c.r, c.g, c.b];
                let i = *index.entry(rgb).or_insert_with(|| {
                    colors.push(rgb);
                    colors.len() - 1
                });
                if i > 255 {
                    return Err(Error::limit("A GIF holds at most 255 colors"));
                }
                grid[(y + dy) as usize * width as usize + (x + dx) as usize] = i as u8;
            }
        }
        grids.push(grid);
    }
    let mut bits = 1;
    while 1usize << bits < colors.len() {
        bits += 1;
    }
    colors.resize(1 << bits, [0; 3]);
    let mut out = b"GIF89a".to_vec();
    out.extend(w.to_le_bytes());
    out.extend(h.to_le_bytes());
    out.extend([0xf0 | (bits as u8 - 1), 0, 0]);
    out.extend(colors.iter().flatten());
    if looping {
        out.extend(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00");
    }
    // Hundredths of a second, rounded over the whole so that errors do not add up.
    let (mut ticks, mut shown) = (0u64, 0u64);
    for (grid, (_, t)) in grids.iter().zip(frames) {
        ticks += *t as u64;
        let until = (ticks * 100 + 30) / 60;
        let delay = (until - shown).clamp(2, 65535);
        shown = until;
        out.extend([0x21, 0xf9, 4, 0b1001]);
        out.extend((delay as u16).to_le_bytes());
        out.extend([0, 0, 0x2c, 0, 0, 0, 0]);
        out.extend(w.to_le_bytes());
        out.extend(h.to_le_bytes());
        out.push(0);
        let least = bits.max(2);
        out.push(least as u8);
        for block in lzw(grid, least).chunks(255) {
            out.push(block.len() as u8);
            out.extend(block);
        }
        out.push(0);
    }
    out.push(0x3b);
    Ok(out)
}

fn lzw(pixels: &[u8], least: u32) -> Vec<u8> {
    let (clear, end) = (1u32 << least, (1u32 << least) + 1);
    let mut out = Vec::new();
    let (mut buffer, mut held) = (0u32, 0u32);
    let mut width = least + 1;
    let mut put = |code: u32, width: u32| {
        buffer |= code << held;
        held += width;
        while held >= 8 {
            out.push(buffer as u8);
            buffer >>= 8;
            held -= 8;
        }
        (buffer, held)
    };
    let mut table = std::collections::HashMap::new();
    let mut next = end + 1;
    put(clear, width);
    let mut rest = pixels.iter();
    let mut prefix = rest.next().copied().unwrap_or(0) as u32;
    for &p in rest {
        if let Some(&code) = table.get(&(prefix, p)) {
            prefix = code;
            continue;
        }
        put(prefix, width);
        if next == 4096 {
            put(clear, width);
            table.clear();
            next = end + 1;
            width = least + 1;
        } else {
            table.insert((prefix, p), next);
            if next == 1 << width {
                width += 1;
            }
            next += 1;
        }
        prefix = p as u32;
    }
    put(prefix, width);
    // The decoder grows its codes as it adds the entry for this last one.
    if next == 1 << width && width < 12 {
        width += 1;
    }
    let (left, held) = put(end, width);
    if held > 0 {
        out.push(left as u8);
    }
    out
}
