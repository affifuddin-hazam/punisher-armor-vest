//! Makes the skull vest's three model files out of the player's own game: reads three models of the game's military
//! vest from packs.rpf, applies the recipe (which holds only differences), and writes loose files for the mod loader.
//! Nothing of the game is changed.
use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use vicerpf_core::{exe::Exe, hash::name64, rpf::Archive};

static RECIPE: &[u8] = include_bytes!("vest.recipe");
const EXE: &str = "game_scarlett_master.exe";
const MODELS: u64 = 0xfd4f_5faa_183b_2f0f;

struct In<'a>(&'a [u8]);
impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        ensure!(n <= self.0.len(), "the recipe is cut short");
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<usize> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into()?) as usize)
    }
    fn text(&mut self) -> Result<String> {
        let n = self.u8()? as usize;
        Ok(String::from_utf8(self.take(n)?.to_vec())?)
    }
}

/// One model: (its name in the game, the new file's name, how to make it).
struct Part<'a> {
    from: String,
    to: String,
    from_sha: &'a [u8],
    to_sha: &'a [u8],
    to_len: usize,
    body: &'a [u8],
}

fn parts(z: &[u8]) -> Result<Vec<Part<'_>>> {
    let mut r = In(z);
    ensure!(r.take(4)? == b"VSTR", "not a recipe");
    let n = r.u32()?;
    (0..n)
        .map(|_| {
            let len = r.u32()?;
            let mut p = In(r.take(len)?);
            p.u32()?;
            let from_sha = p.take(32)?;
            let to_len = p.u32()?;
            let to_sha = p.take(32)?;
            Ok(Part { from_sha, to_len, to_sha, from: p.text()?, to: p.text()?, body: p.0 })
        })
        .collect()
}

fn make(p: &Part, src: &[u8]) -> Result<Vec<u8>> {
    ensure!(Sha256::digest(src).as_slice() == p.from_sha, "the game's vest model is another version than the one this was made for (1.0.2.1)");
    let mut r = In(p.body);
    let mut tables = Vec::new();
    for _ in 0..r.u32()? {
        let n = r.u32()?;
        tables.push(r.take(n * 2)?);
    }
    let mut out = Vec::with_capacity(p.to_len);
    for _ in 0..r.u32()? {
        match r.u8()? {
            1 => {
                let (at, n) = (r.u32()?, r.u32()?);
                out.extend_from_slice(src.get(at..at + n).context("past the model")?);
            }
            2 => {
                let n = r.u32()?;
                out.extend_from_slice(r.take(n)?);
            }
            3 => {
                let (n, stride, base, table) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?);
                let t = tables.get(table).context("no such table")?;
                ensure!(t.len() == n * 2, "table size");
                let d = r.take(n * stride)?;
                for i in 0..n {
                    let from = base + stride * u16::from_le_bytes([t[2 * i], t[2 * i + 1]]) as usize;
                    let row = src.get(from..from + stride).context("past the model")?;
                    // the differences are stored column by column
                    out.extend(row.iter().enumerate().map(|(k, b)| b.wrapping_add(d[k * n + i])));
                }
            }
            k => bail!("unknown step {k}"),
        }
    }
    ensure!(out.len() == p.to_len && Sha256::digest(&out).as_slice() == p.to_sha, "the new model came out wrong");
    Ok(out)
}

fn is_game(d: &Path) -> bool {
    d.join(EXE).is_file() && d.join("packs.rpf").is_file()
}

/// The game folder: given, above this program, or asked for.
fn game_folder(own: &Path) -> Result<PathBuf> {
    if let Some(a) = std::env::args_os().nth(1) {
        let d = PathBuf::from(a);
        ensure!(is_game(&d), "{} has no {EXE} and packs.rpf", d.display());
        return Ok(d);
    }
    if let Some(d) = own.ancestors().find(|d| is_game(d)) {
        return Ok(d.to_path_buf());
    }
    println!("Which folder is the game in? It holds {EXE} and packs.rpf.");
    loop {
        print!("Drag that folder here and press Enter: ");
        std::io::stdout().flush()?;
        let mut line = String::new();
        ensure!(std::io::stdin().read_line(&mut line)? > 0, "no folder given");
        let d = PathBuf::from(line.trim().trim_matches('"'));
        if is_game(&d) {
            return Ok(d);
        }
        println!("  {EXE} and packs.rpf aren't both in {}", d.display());
    }
}

fn run() -> Result<()> {
    println!("The Punisher Armor Vest setup\n");
    let me = std::env::current_exe()?;
    let own = me.parent().context("no folder")?;
    // <mods>\SkullVest\SkullVestSetup.exe
    let mods = own.parent().context("Put the SkullVest folder in your layer's mods folder first")?;
    let looks = own.file_name().is_some_and(|n| n.eq_ignore_ascii_case("SkullVest")) && mods.file_name().is_some_and(|n| n.eq_ignore_ascii_case("mods"));
    ensure!(looks, "Put the SkullVest folder in your layer's mods folder first, then run this from there");
    let game = game_folder(own)?;
    println!("Game:  {}\nReading the vest from packs.rpf...", game.display());
    let exe = Exe::load(&game.join(EXE)).context("reading the game's executable")?;
    let top = Archive::open(&exe, &game.join("packs.rpf"))?;
    let e = top.entries.iter().find(|e| e.name == MODELS).context("packs.rpf doesn't hold the vest models (another game version?)")?;
    let models = top.nested(&exe, e, "models")?;
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(RECIPE).read_to_end(&mut raw)?;
    let mut made = Vec::new();
    for p in parts(&raw)? {
        let key = u64::from_str_radix(&p.from, 16).unwrap_or_else(|_| name64(&p.from));
        let e = models.entries.iter().find(|e| e.name == key).with_context(|| format!("{} isn't in packs.rpf", p.from))?;
        let src = models.read(&exe, e)?;
        made.push((p.to.clone(), make(&p, &src).with_context(|| p.to.clone())?));
    }
    // All three are right: only now is anything written.
    let to = mods.join("loose").join("SkullVest").join("stream");
    std::fs::create_dir_all(&to)?;
    for (name, bytes) in &made {
        let f = to.join(format!("{name}.zdd"));
        let part = to.join(format!("{name}.part"));
        std::fs::write(&part, bytes)?;
        std::fs::rename(&part, &f)?;
        println!("  made {}", f.display());
    }
    println!("\nDone. Your game files were not changed. Start the game: as Jason, pick the vest in the item wheel.");
    Ok(())
}

fn main() {
    let r = run();
    if let Err(e) = &r {
        println!("\nIt didn't work: {e:#}\nNothing was changed.");
    }
    if std::env::args_os().nth(1).is_none() {
        println!("\nPress Enter to close.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    std::process::exit(r.is_err() as i32);
}
