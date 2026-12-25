use anyhow::{Context, Result, bail, ensure};
use image::{Rgba, RgbaImage};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct AtlasManifest {
    pub image: String,
    pub frames: Vec<AtlasFrame>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct AtlasFrame {
    pub file: String,
    #[serde(default)]
    pub index: u32,
    pub id: u32,
    pub source_offset: u32,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    /// World-space canvas dimensions. High-density replacements can carry more
    /// texture pixels while retaining the placement contract of the original sprite.
    #[serde(default)]
    pub logical_size: Option<[u32; 2]>,
    /// Pixel in the source image that should land on the engine's sprite anchor.
    /// Coordinates are in logical pixels when `logical_size` is present. Extracted
    /// atlases omit both fields and retain the historical bottom-center behavior.
    #[serde(default)]
    pub anchor: Option<[f32; 2]>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct AtlasSource {
    pub name: String,
    pub dir: PathBuf,
    pub image_path: PathBuf,
    pub manifest: AtlasManifest,
    by_id: HashMap<u32, usize>,
    decoded_image: Option<RgbaImage>,
}

impl AtlasSource {
    pub fn load(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref().to_path_buf();
        let manifest_path = dir.join("atlas.json");
        let manifest_text = fs::read_to_string(&manifest_path)
            .with_context(|| format!("reading atlas manifest {}", manifest_path.display()))?;
        let mut manifest: AtlasManifest = serde_json::from_str(&manifest_text)
            .with_context(|| format!("parsing atlas manifest {}", manifest_path.display()))?;
        // Older PC extraction manifests omitted `index`; normalize every atlas to its
        // manifest order so runtime animation metadata stays deterministic.
        for (index, frame) in manifest.frames.iter_mut().enumerate() {
            frame.index = index as u32;
        }
        let image_path = dir.join(&manifest.image);
        let name = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("atlas")
            .to_owned();
        let by_id = manifest
            .frames
            .iter()
            .enumerate()
            .map(|(index, frame)| (frame.id, index))
            .collect();

        Ok(Self {
            name,
            dir,
            image_path,
            manifest,
            by_id,
            decoded_image: None,
        })
    }

    pub fn from_rgba(name: impl Into<String>, image: RgbaImage, frames: Vec<AtlasFrame>) -> Self {
        let name = name.into();
        let by_id = frames
            .iter()
            .enumerate()
            .map(|(index, frame)| (frame.id, index))
            .collect();
        Self {
            dir: PathBuf::new(),
            image_path: PathBuf::from(format!("<{name}>")),
            manifest: AtlasManifest {
                image: format!("{name}.png"),
                frames,
            },
            name,
            by_id,
            decoded_image: Some(image),
        }
    }

    pub fn from_image_path(name: impl Into<String>, image_path: PathBuf, id: u32) -> Result<Self> {
        let name = name.into();
        let (w, h) = image::image_dimensions(&image_path)
            .with_context(|| format!("reading image {}", image_path.display()))?;
        Ok(Self {
            dir: image_path.parent().unwrap_or(Path::new("")).to_path_buf(),
            image_path: image_path.clone(),
            manifest: AtlasManifest {
                image: image_path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                frames: vec![AtlasFrame {
                    file: image_path.to_string_lossy().into_owned(),
                    index: 0,
                    id,
                    source_offset: 0,
                    x: 0,
                    y: 0,
                    w,
                    h,
                    logical_size: None,
                    anchor: None,
                }],
            },
            name,
            by_id: HashMap::from([(id, 0)]),
            decoded_image: None,
        })
    }

    pub fn load_rgba(&self) -> Result<RgbaImage> {
        if let Some(image) = &self.decoded_image {
            return Ok(image.clone());
        }
        image::open(&self.image_path)
            .with_context(|| format!("loading atlas image {}", self.image_path.display()))
            .map(|image| image.to_rgba8())
    }

    #[allow(dead_code)]
    pub fn frame_by_id(&self, id: u32) -> Option<&AtlasFrame> {
        self.by_id
            .get(&id)
            .and_then(|index| self.manifest.frames.get(*index))
    }

    #[allow(dead_code)]
    pub fn frame_by_index(&self, index: usize) -> Option<&AtlasFrame> {
        self.manifest.frames.get(index)
    }

    pub fn sorted_ids(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.manifest.frames.iter().map(|frame| frame.id).collect();
        ids.sort_unstable();
        ids
    }
}

impl AtlasFrame {
    pub fn display_size(&self) -> (u32, u32) {
        self.logical_size
            .map(|[w, h]| (w, h))
            .unwrap_or((self.w, self.h))
    }
}

pub fn load_sprite_sources(asset_root: impl AsRef<Path>) -> Result<Vec<AtlasSource>> {
    let root = asset_root.as_ref();
    let (sprite_root, preferred): (PathBuf, &[&str]) = if root.join("sprites").is_dir() {
        (
            root.join("sprites"),
            &[
                "SPRT_00129_ShapeData",
                "SPRT_00130_ShapeData",
                "SPRT_00128_ShapeData",
            ],
        )
    } else if root.join("win95_tiles").is_dir() {
        (root.join("win95_tiles"), &["LARGE", "SPECIAL", "SMALLMED"])
    } else if root.join("tiles/SC2000_DAT").is_dir() {
        (root.join("tiles/SC2000_DAT"), &["large", "other", "small"])
    } else if root.join("large/atlas.json").is_file() {
        (root.to_path_buf(), &["large", "other", "small"])
    } else {
        bail!(
            "{} is not a supported extracted Mac, Win95, DOS/GOG, or SCURK graphics pack",
            root.display()
        );
    };

    preferred
        .iter()
        .map(|name| AtlasSource::load(sprite_root.join(name)))
        .collect()
}

/// Private UI namespace, separate from the world sprite and traffic banks.
pub const NEWSPAPER_PICTURE_BASE: u32 = 70_000;
pub const WIN95_NEWSPAPER_PICTURE_BASE: u32 = 71_000;
/// Win95 `GRAPHICS\2000win.bmp`, painted unscaled by the `joke` cheat dialog.
pub const WIN95_JOKE_PICTURE_ID: u32 = 72_000;
const JOKE_PICTURE_Y: u32 = 938;
/// Win95 `GRAPHICS\about.bmp`, painted at the About dialog client origin.
pub const WIN95_ABOUT_PICTURE_ID: u32 = 72_001;
const ABOUT_PICTURE_Y: u32 = JOKE_PICTURE_Y + 333;
const ABOUT_PICTURE_H: u32 = 300;

/// Load imported editorial pictures and Mac weather PICTs into a private UI atlas.
/// Keep their UI IDs separate from road-traffic masks, which also use IDs 400..411.
pub fn load_newspaper_pictures(roots: &[PathBuf]) -> Result<Option<AtlasSource>> {
    let mut atlas = RgbaImage::new(640, ABOUT_PICTURE_Y + ABOUT_PICTURE_H);
    let mut frames = Vec::new();
    let pictures = (400..=411u32)
        .map(|id| (id, false, id - 400))
        .chain((400..=411u32).map(|id| (id, true, 12 + id - 400)))
        .chain((700..=711u32).map(|id| (id, false, 24 + id - 700)));
    for (picture, win95, index) in pictures {
        let find = |windows: bool| {
            roots
                .iter()
                .map(|root| {
                    if windows {
                        root.join(format!("bitmaps_png/{picture}.png"))
                    } else {
                        root.join(format!("pict/PICT_{picture:05}.png"))
                    }
                })
                .find(|path| path.is_file())
        };
        let path = find(win95).or_else(|| find(!win95));
        let Some(path) = path else { continue };
        let image = image::open(&path)
            .with_context(|| format!("loading newspaper picture {}", path.display()))?
            .to_rgba8();
        let image = if image.width() > 156 || image.height() > 100 {
            image::imageops::thumbnail(&image, 156, 100)
        } else {
            image
        };
        let (x, y) = ((index % 4) * 160 + 2, (index / 4) * 104 + 2);
        image::imageops::overlay(&mut atlas, &image, i64::from(x), i64::from(y));
        frames.push(AtlasFrame {
            index,
            id: if win95 {
                WIN95_NEWSPAPER_PICTURE_BASE
            } else {
                NEWSPAPER_PICTURE_BASE
            } + picture,
            file: path.to_string_lossy().into_owned(),
            source_offset: 0,
            x,
            y,
            w: image.width(),
            h: image.height(),
            logical_size: None,
            anchor: None,
        });
    }
    if let Some(path) = roots.iter().find_map(|root| {
        ["2000WIN.png", "2000win.png"]
            .into_iter()
            .map(|name| root.join("bitmaps_png").join(name))
            .find(|path| path.is_file())
    }) {
        let image = image::open(&path)
            .with_context(|| format!("loading joke picture {}", path.display()))?
            .to_rgba8();
        let image = image::imageops::crop_imm(
            &image,
            0,
            0,
            image.width().min(640),
            image.height().min(333),
        )
        .to_image();
        image::imageops::overlay(&mut atlas, &image, 0, i64::from(JOKE_PICTURE_Y));
        frames.push(AtlasFrame {
            index: 36,
            id: WIN95_JOKE_PICTURE_ID,
            file: path.to_string_lossy().into_owned(),
            source_offset: 0,
            x: 0,
            y: JOKE_PICTURE_Y,
            w: image.width(),
            h: image.height(),
            logical_size: None,
            anchor: None,
        });
    }
    if let Some(path) = roots.iter().find_map(|root| {
        ["ABOUT.png", "about.png"]
            .into_iter()
            .map(|name| root.join("bitmaps_png").join(name))
            .find(|path| path.is_file())
    }) {
        let image = image::open(&path)
            .with_context(|| format!("loading about picture {}", path.display()))?
            .to_rgba8();
        let image = image::imageops::crop_imm(
            &image,
            0,
            0,
            image.width().min(640),
            image.height().min(ABOUT_PICTURE_H),
        )
        .to_image();
        image::imageops::overlay(&mut atlas, &image, 0, i64::from(ABOUT_PICTURE_Y));
        frames.push(AtlasFrame {
            index: 37,
            id: WIN95_ABOUT_PICTURE_ID,
            file: path.to_string_lossy().into_owned(),
            source_offset: 0,
            x: 0,
            y: ABOUT_PICTURE_Y,
            w: image.width(),
            h: image.height(),
            logical_size: None,
            anchor: None,
        });
    }
    Ok((!frames.is_empty()).then(|| AtlasSource::from_rgba("newspaper_pictures", atlas, frames)))
}

/// Mac PICT 503, the two-row Power popup drawn by CODE 11 `0x346`
/// ("PictMenu"), scaled like the PICT 500 palette sheet.
pub fn load_mac_power_menu_picture(asset_root: impl AsRef<Path>) -> Result<Option<AtlasSource>> {
    let path = asset_root.as_ref().join("pict/PICT_00503.png");
    if !path.is_file() {
        return Ok(None);
    }
    let image = image::open(&path)?.to_rgba8();
    if image.dimensions() != (MAC_POWER_MENU_W, MAC_POWER_MENU_H) {
        return Ok(None);
    }
    let (w, h) = (MAC_POWER_MENU_W * 8, MAC_POWER_MENU_H * 8);
    let normal = image::imageops::resize(&image, w, h, image::imageops::FilterType::Nearest);
    let mut sheet = image::RgbaImage::new(w, h * 2);
    image::imageops::replace(&mut sheet, &normal, 0, 0);
    image::imageops::replace(
        &mut sheet,
        &mac_pressed_menu_picture(&normal),
        0,
        i64::from(h),
    );
    let frame = |id: u32, y: u32| AtlasFrame {
        file: path.to_string_lossy().into_owned(),
        index: id - 1,
        id,
        source_offset: 0,
        x: 0,
        y,
        w,
        h,
        logical_size: None,
        anchor: None,
    };
    Ok(Some(AtlasSource::from_rgba(
        "mac_power_menu",
        sheet,
        vec![frame(1, 0), frame(2, h)],
    )))
}

/// Mac PICTs 128 (key), 403 (failure), 406 (bankruptcy) and 407 (parade), drawn by CODE 2
/// `0x1412` ("PictureDialog") for the CODE 14 `0x2050` outcomes, or the
/// Win95 `Bitmaps\<id>.bmp` files that PE DIALOG 163 loads for the same
/// outcomes. Frame ids are the picture ids; pixels stay at native size.
pub fn load_outcome_pictures(
    asset_root: impl AsRef<Path>,
    mac: bool,
) -> Result<Option<AtlasSource>> {
    let mut images = Vec::new();
    for id in MAC_OUTCOME_PICTS {
        let root = asset_root.as_ref();
        let path = if mac {
            root.join(format!("pict/PICT_{id:05}.png"))
        } else {
            root.join(format!("bitmaps_png/{id}.png"))
        };
        if !path.is_file() {
            return Ok(None);
        }
        images.push((id, path.clone(), image::open(&path)?.to_rgba8()));
    }
    let w = images
        .iter()
        .map(|(_, _, image)| image.width())
        .max()
        .unwrap_or(0);
    let h = images.iter().map(|(_, _, image)| image.height()).sum();
    let mut sheet = image::RgbaImage::new(w, h);
    let mut frames = Vec::new();
    let mut y = 0;
    for (index, (id, path, image)) in images.into_iter().enumerate() {
        image::imageops::replace(&mut sheet, &image, 0, i64::from(y));
        frames.push(AtlasFrame {
            file: path.to_string_lossy().into_owned(),
            index: index as u32,
            id: u32::from(id),
            source_offset: 0,
            x: 0,
            y,
            w: image.width(),
            h: image.height(),
            logical_size: None,
            anchor: None,
        });
        y += image.height();
    }
    Ok(Some(AtlasSource::from_rgba(
        if mac {
            "mac_outcome_pictures"
        } else {
            "win95_outcome_pictures"
        },
        sheet,
        frames,
    )))
}

pub const MAC_OUTCOME_PICTS: [u16; 4] = [128, 403, 406, 407];

/// `pltt 0` entries `0x8a..=0x9a`, the grey ramp.
const MAC_GREY_RAMP: [u8; 17] = [
    243, 227, 215, 199, 187, 171, 159, 143, 131, 115, 103, 87, 75, 59, 47, 31, 19,
];

/// CODE 6 `0x572` highlights a PictMenu cell by rewriting each pixel index
/// `0x8a..=0x9a` to `0x124 - index`, mirroring the grey ramp.
pub fn mac_pressed_menu_picture(image: &image::RgbaImage) -> image::RgbaImage {
    let mut pressed = image.clone();
    for pixel in pressed.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        if r == g
            && g == b
            && let Some(index) = MAC_GREY_RAMP.iter().position(|&grey| grey == r)
        {
            let grey = MAC_GREY_RAMP[MAC_GREY_RAMP.len() - 1 - index];
            pixel.0 = [grey, grey, grey, a];
        }
    }
    pressed
}

pub const MAC_POWER_MENU_W: u32 = 73;
pub const MAC_POWER_MENU_H: u32 = 30;

/// Mac PICT 519: the 14-by-154 icon strip in the City Industry window.
pub const MAC_INDUSTRY_PICTURE_ID: u32 = 519;
pub const MAC_INDUSTRY_PICTURE_SIZE: (u32, u32) = (14, 154);

pub fn load_mac_industry_picture(asset_root: impl AsRef<Path>) -> Result<Option<AtlasSource>> {
    let path = asset_root.as_ref().join("pict/PICT_00519.png");
    if !path.is_file() {
        return Ok(None);
    }
    let image = image::open(&path)?.to_rgba8();
    if image.dimensions() != MAC_INDUSTRY_PICTURE_SIZE {
        return Ok(None);
    }
    let (w, h) = image.dimensions();
    Ok(Some(AtlasSource::from_rgba(
        "mac_industry_picture",
        image,
        vec![AtlasFrame {
            file: path.to_string_lossy().into_owned(),
            index: 0,
            id: MAC_INDUSTRY_PICTURE_ID,
            source_offset: 0,
            x: 0,
            y: 0,
            w,
            h,
            logical_size: None,
            anchor: None,
        }],
    )))
}

/// Win95 RT_BITMAP 178: the matching 14-by-154 City Industry icon strip.
pub const WIN95_INDUSTRY_BITMAP_ID: u32 = 178;
pub const WIN95_INDUSTRY_BITMAP_SIZE: (u32, u32) = (14, 154);

pub fn load_win95_industry_picture(roots: &[PathBuf]) -> Result<Option<AtlasSource>> {
    for root in roots {
        let path = root.join("bitmaps_png/178.png");
        if !path.is_file() {
            continue;
        }
        let image = image::open(&path)?.to_rgba8();
        if image.dimensions() != WIN95_INDUSTRY_BITMAP_SIZE {
            continue;
        }
        let (w, h) = image.dimensions();
        return Ok(Some(AtlasSource::from_rgba(
            "win95_industry_picture",
            image,
            vec![AtlasFrame {
                file: path.to_string_lossy().into_owned(),
                index: 0,
                id: WIN95_INDUSTRY_BITMAP_ID,
                source_offset: 0,
                x: 0,
                y: 0,
                w,
                h,
                logical_size: None,
                anchor: None,
            }],
        )));
    }
    Ok(None)
}

/// Project-authored high-density toolbar sheets are used with every original game edition.
pub fn load_ui_palette_sources(asset_root: impl AsRef<Path>) -> Result<Vec<AtlasSource>> {
    fn bundled(name: &str, bytes: &[u8]) -> Result<AtlasSource> {
        let image = image::load_from_memory(bytes)
            .with_context(|| format!("decoding bundled {name} toolbar artwork"))?
            .to_rgba8();
        let (w, h) = image.dimensions();
        Ok(AtlasSource::from_rgba(
            name,
            image,
            vec![AtlasFrame {
                file: format!("{name}.png"),
                index: 0,
                id: 1,
                source_offset: 0,
                x: 0,
                y: 0,
                w,
                h,
                logical_size: None,
                anchor: None,
            }],
        ))
    }

    fn light_variant(source: AtlasSource, name: &str) -> AtlasSource {
        let mut image = source
            .decoded_image
            .expect("bundled toolbar has decoded image");
        for pixel in image.pixels_mut() {
            let [r, g, b, a] = pixel.0;
            // Recolor only the palette's muted blue/teal chrome. Saturated tool
            // symbols, highlights, and near-black outlines retain their artwork.
            if a > 0 && r >= 18 && r < 150 && g > r + 6 && b > g + 4 && b < 180 {
                let luminance = (u16::from(r) * 3 + u16::from(g) * 6 + u16::from(b)) / 10;
                let shade = (236i32 - (i32::from(luminance) - 35) * 2 / 3).clamp(166, 242) as u8;
                pixel.0 = [shade.saturating_sub(12), shade.saturating_sub(5), shade, a];
            }
        }
        AtlasSource::from_rgba(name, image, source.manifest.frames)
    }

    let city = bundled(
        "citygame_city_toolbar",
        include_bytes!("../assets/ui/citygame-toolbar/city.png"),
    )?;
    let edit = bundled(
        "citygame_edit_toolbar",
        include_bytes!("../assets/ui/citygame-toolbar/edit-map.png"),
    )?;
    let city_light = light_variant(city.clone(), "citygame_city_toolbar_light");
    let edit_light = light_variant(edit.clone(), "citygame_edit_toolbar_light");
    let original_city_path = asset_root.as_ref().join("pict/PICT_00500.png");
    let classic_city = if original_city_path.is_file() {
        let image = image::open(&original_city_path)?.to_rgba8();
        if image.dimensions() == (71, 312) {
            let image =
                image::imageops::resize(&image, 568, 2496, image::imageops::FilterType::Nearest);
            AtlasSource::from_rgba(
                "classic_city_toolbar",
                image,
                vec![AtlasFrame {
                    file: original_city_path.to_string_lossy().into_owned(),
                    index: 0,
                    id: 1,
                    source_offset: 0,
                    x: 0,
                    y: 0,
                    w: 568,
                    h: 2496,
                    logical_size: None,
                    anchor: None,
                }],
            )
        } else {
            bundled(
                "classic_city_toolbar",
                include_bytes!("../assets/ui/citygame-toolbar/city-classic.png"),
            )?
        }
    } else {
        bundled(
            "classic_city_toolbar",
            include_bytes!("../assets/ui/citygame-toolbar/city-classic.png"),
        )?
    };
    Ok(vec![
        city,
        edit,
        classic_city,
        bundled(
            "classic_edit_toolbar",
            include_bytes!("../assets/ui/citygame-toolbar/edit-map-classic.png"),
        )?,
        city_light,
        edit_light,
        bundled(
            "win95_neighbor_population_icons",
            include_bytes!("../assets/ui/win95-neighbor.png"),
        )?,
    ])
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeReplacementPack {
    schema_version: u32,
    id: String,
    name: String,
    kind: String,
    author: String,
    license: String,
    assets: Vec<RuntimeReplacementAsset>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeReplacementAsset {
    key: String,
    file: String,
    status: String,
    #[serde(default)]
    anchor: Option<[f32; 2]>,
    #[serde(default)]
    logical_size: Option<[u32; 2]>,
    #[serde(default)]
    animation: Option<String>,
}

/// Build one in-memory atlas from reviewed sprite entries in an authored pack.
/// Draft entries remain visible in the asset browser but cannot affect live gameplay.
pub fn load_replacement_sprite_source(root: impl AsRef<Path>) -> Result<Option<AtlasSource>> {
    // A slightly wider replacement atlas keeps the growing reviewed 8x sprite
    // set below the 16k texture-height limit while remaining under 8k on either axis.
    const MAX_WIDTH: u32 = 6656;
    const MAX_ATLAS_HEIGHT: u32 = 16_384;
    let root = root
        .as_ref()
        .canonicalize()
        .with_context(|| format!("opening replacement pack {}", root.as_ref().display()))?;
    let manifest_path = root.join("asset-pack.json");
    let pack: RuntimeReplacementPack = serde_json::from_slice(&fs::read(&manifest_path)?)
        .with_context(|| format!("reading {}", manifest_path.display()))?;
    ensure!(
        pack.schema_version == 1 && pack.kind == "replacement",
        "expected schema_version 1 and kind replacement"
    );
    ensure!(
        !pack.id.trim().is_empty()
            && !pack.name.trim().is_empty()
            && !pack.author.trim().is_empty()
            && !pack.license.trim().is_empty(),
        "replacement pack metadata is incomplete"
    );

    let mut seen = BTreeSet::new();
    let mut sprites = Vec::new();
    for entry in pack.assets {
        ensure!(
            seen.insert(entry.key.clone()),
            "duplicate replacement key {}",
            entry.key
        );
        ensure!(
            matches!(entry.status.as_str(), "draft" | "reviewed"),
            "status must be draft or reviewed"
        );
        if entry.status != "reviewed" || !entry.key.starts_with("citygame.sprite.") {
            continue;
        }
        ensure!(
            entry
                .animation
                .as_ref()
                .is_some_and(|note| !note.trim().is_empty()),
            "reviewed sprite {} requires an animation note",
            entry.key
        );
        let anchor = entry
            .anchor
            .filter(|values| values.iter().all(|value| value.is_finite()))
            .with_context(|| format!("reviewed sprite {} requires a finite anchor", entry.key))?;
        if let Some([w, h]) = entry.logical_size {
            ensure!(
                w > 0 && h > 0,
                "logical_size must be positive for {}",
                entry.key
            );
        }
        let id = entry.key["citygame.sprite.".len()..]
            .parse::<u32>()
            .with_context(|| format!("invalid sprite key {}", entry.key))?;
        let relative = Path::new(&entry.file);
        ensure!(
            !relative.is_absolute()
                && !relative
                    .components()
                    .any(|component| matches!(component, Component::ParentDir)),
            "replacement file must stay inside its pack"
        );
        let path = root.join(relative).canonicalize().with_context(|| {
            format!(
                "opening replacement sprite {}",
                root.join(relative).display()
            )
        })?;
        ensure!(
            path.starts_with(&root),
            "replacement file must stay inside its pack"
        );
        ensure!(
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png")),
            "replacement sprite {} must be a PNG",
            entry.key
        );
        let image = image::open(&path)
            .with_context(|| format!("reading replacement sprite {}", path.display()))?
            .to_rgba8();
        ensure!(
            image.width() <= MAX_WIDTH && image.height() <= MAX_ATLAS_HEIGHT,
            "replacement sprite {} is too large",
            entry.key
        );
        sprites.push((id, entry.file, anchor, entry.logical_size, image));
    }
    if sprites.is_empty() {
        return Ok(None);
    }
    sprites.sort_by_key(|(id, _, _, _, _)| *id);

    // Pack tall sprites together to avoid wasting a short row's height on a
    // single large building. Keep the placement vector in sprite-ID order so
    // frame indices and lookups remain stable.
    let mut pack_order: Vec<usize> = (0..sprites.len()).collect();
    pack_order.sort_by_key(|&index| {
        let image = &sprites[index].4;
        (
            std::cmp::Reverse(image.height()),
            std::cmp::Reverse(image.width()),
        )
    });

    let mut cursor_x = 0;
    let mut cursor_y = 0;
    let mut row_height = 0;
    let mut width = 0;
    let mut placements = vec![None; sprites.len()];
    for index in pack_order {
        let (id, file, anchor, logical_size, image) = &sprites[index];
        if cursor_x > 0 && cursor_x + image.width() > MAX_WIDTH {
            cursor_x = 0;
            cursor_y += row_height;
            row_height = 0;
        }
        placements[index] = Some(AtlasFrame {
            file: file.clone(),
            index: index as u32,
            id: *id,
            source_offset: 0,
            x: cursor_x,
            y: cursor_y,
            w: image.width(),
            h: image.height(),
            logical_size: *logical_size,
            anchor: Some(*anchor),
        });
        cursor_x += image.width();
        row_height = row_height.max(image.height());
        width = width.max(cursor_x);
    }
    let placements: Vec<AtlasFrame> = placements
        .into_iter()
        .map(|placement| placement.expect("every replacement sprite is packed"))
        .collect();
    let height = (cursor_y + row_height).max(1);
    ensure!(
        height <= MAX_ATLAS_HEIGHT,
        "replacement atlas height {height} exceeds the {MAX_ATLAS_HEIGHT}-pixel GPU texture limit; use a wider atlas or split the pack"
    );
    let mut atlas = RgbaImage::from_pixel(width.max(1), height, Rgba([0, 0, 0, 0]));
    for ((_, _, _, _, sprite), frame) in sprites.iter().zip(&placements) {
        image::imageops::overlay(&mut atlas, sprite, i64::from(frame.x), i64::from(frame.y));
    }
    Ok(Some(AtlasSource::from_rgba(
        format!("replacement_{}", pack.id),
        atlas,
        placements,
    )))
}

#[cfg(test)]
mod tests;
