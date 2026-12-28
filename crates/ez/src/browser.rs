//! `ez browser`: the browser of this computer for a model, as an MCP server on the standard input and output.

use ez_browser::{Options, serve};
use tokio::io::{BufReader, stdin, stdout};

/// Answers calls until the input ends.
pub(crate) fn browser(options: Options) -> std::io::Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    let served = runtime.block_on(serve(options, BufReader::new(stdin()), stdout()));
    // Reading the input cannot be stopped, and would keep the program open.
    runtime.shutdown_background();
    served
}
