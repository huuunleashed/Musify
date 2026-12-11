//! A track kept on this computer (`downloads`), read the way the demuxer reads one over HTTP:
//! bytes at an offset. The whole file is on the disk, so a seek costs one read and the track
//! needs no connection.

use std::fs::File;
use std::io;
use std::path::Path;

use super::mp4::Source;

pub struct LocalFile {
    file: File,
    size: u64,
}

impl LocalFile {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        Ok(Self { file, size })
    }
}

impl Source for LocalFile {
    fn size(&self) -> u64 {
        self.size
    }

    /// Reads at `offset` without moving a cursor, so no reader waits on another.
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        #[cfg(windows)]
        {
            std::os::windows::fs::FileExt::seek_read(&self.file, buf, offset)
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::FileExt::read_at(&self.file, buf, offset)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::mp4::Demuxer;

    fn scratch(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("musify-local-{name}-{}.m4a", std::process::id()))
    }

    #[test]
    fn it_reads_where_it_is_asked_to() {
        let path = scratch("reads");
        std::fs::write(&path, b"0123456789").unwrap();
        let file = LocalFile::open(&path).unwrap();
        assert_eq!(file.size(), 10);
        let mut buf = [0u8; 4];
        assert_eq!(file.read_at(3, &mut buf).unwrap(), 4);
        assert_eq!(&buf, b"3456");
        // Reads do not depend on where the last one ended.
        assert_eq!(file.read_at(0, &mut buf).unwrap(), 4);
        assert_eq!(&buf, b"0123");
        // Past the end there is nothing; at the end a short read.
        assert_eq!(file.read_at(10, &mut buf).unwrap(), 0);
        assert_eq!(file.read_at(8, &mut buf).unwrap(), 2);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_missing_file_is_an_error_not_silence() {
        assert!(LocalFile::open(&scratch("missing")).is_err());
    }

    #[test]
    fn the_demuxer_plays_a_file_from_the_disk_and_seeks_in_it() {
        let path = scratch("demux");
        std::fs::write(&path, crate::audio::mp4::tests::file(3, true)).unwrap();
        let mut demuxer = Demuxer::open(LocalFile::open(&path).unwrap()).unwrap();
        let mut buf = Vec::new();
        let first = demuxer.next(&mut buf).unwrap().expect("a first frame");
        // Another place in the file, then the way back, as a seek does.
        let duration = demuxer.duration().expect("the index gives a length");
        demuxer.seek(duration * 0.8).unwrap();
        let later = demuxer
            .next(&mut buf)
            .unwrap()
            .expect("a frame near the end");
        assert!(later.time > first.time);
        demuxer.seek(0.0).unwrap();
        let again = demuxer
            .next(&mut buf)
            .unwrap()
            .expect("the first frame again");
        assert_eq!(again.time, first.time);
        let _ = std::fs::remove_file(&path);
    }
}
