use anyhow::{Result, ensure};
use flate2::{Decompress, FlushDecompress, Status};

pub(super) fn inflate(data: &[u8], expected: usize) -> Result<Vec<u8>> {
    // Compressed gumps declare a 32-bit size in a 16-bit packet. Bound both
    // the declared size and the decoder's output before allocating.
    ensure!(expected <= 4 * 1024 * 1024, "UO block exceeds 4 MiB");
    let mut result = vec![0; expected + 1];
    let mut zlib = Decompress::new(true);
    let status = zlib.decompress(data, &mut result, FlushDecompress::Finish)?;
    ensure!(
        status == Status::StreamEnd
            && zlib.total_out() == expected as u64
            && zlib.total_in() == data.len() as u64,
        "Invalid UO zlib block"
    );
    result.truncate(expected);
    Ok(result)
}
