# Reconnect corruption after connection loss

## What happens

Some large downloads from a CDN edge stopped with `the file changed on the server` after
connection drops. The server sent range answers without ETag, Last-Modified or digest. The log
showed repeated:

- `Connection ... was lost while receiving data (end of file before message length reached); retrying`
- `An existing connection was forcibly closed by the remote host` and DNS failures
- followed by a mismatch (`the file changed on the server`) or an overlap failure.

One damaged part had a localized byte shift relative to the server's copy. A second independent
copy was byte-identical, and the full volumes were stable. That pattern is a shifted body, not a
planner split or a wrong range start written by MDM.

## Bounded findings

- 96 live range probes (8 and 32 concurrent HTTP/1.1 requests) against the CDN matched the local
  known-good bytes. No server-wide offset error appeared under normal concurrency.
- The fault-injection test `reconnect_truncation_without_validators_keeps_known_bytes` in
  `crates/engine/tests/e2e.rs` downloads a known file through truncated ranged answers, two
  validator-less edge copies and concurrent reconnects. It asserts the final file matches byte
  for byte and that ranged connections reconnected and restarted after truncation.
- Existing tests cover garbled ranges (`a_finished_files_damaged_range_comes_again`,
  `a_damaged_range_is_never_taken_from_another_version`) and reconnects (`survives_drops_and_503s`).
  None reproduces an MDM write-path corruption.
- A mismatch now writes a report in MDM's own data folder (`resume-reports`) with the failing byte offset, segment cursor, request
  ranges, response status/range/length/validator headers, HTTP version, connection id, the exact
  peer IP and port, bytes read, an FNV-64 of the response body, and recent reset/retry events. It
  omits cookies, authorization headers and bodies and keeps at most 64 responses, 8 mismatches
  and 24 events. Per-response peer IPs show whether DNS moved a download between CDN edge
  addresses during the failure.

## Conclusion

The evidence points outside MDM's planner and write path: the CDN/edge or an intermediary can
deliver a body whose bytes are shifted or otherwise inconsistent after a connection loss or across
the reuse of HTTP/1.1 connections. The exact CDN-side mechanism was not reproduced here and would
need server-side capture at the edge. MDM's overlap comparison is what detects the shift instead of
saving a silently corrupted part.

## Mitigation and user guidance

- Strict resume remains the default: a mismatch stops rather than accepting sampled bytes.
- **Download the whole file again** is the default repair: nothing of what was saved stays, so
  damaged or shifted bytes can't. It costs one full file of traffic, like a Redownload.
- **Download only the damaged parts** fetches the damage found at the places compared and what is
  missing. It needs the file's checksum, because damage between those places shows only there; a
  file that doesn't match it is never given as complete.
- If the same file keeps failing, attach the newest report in `resume-reports` to a report in MDM's
  issue tracker. It contains no credentials or file contents.
