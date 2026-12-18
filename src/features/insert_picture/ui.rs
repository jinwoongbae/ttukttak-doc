//! 그림 넣기: choosing the file.

use std::path::PathBuf;

pub fn pick_file() -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter("그림", &["png", "jpg", "jpeg", "bmp", "gif"]).pick_file()
}
