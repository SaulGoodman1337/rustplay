# UxPlay low-latency test branch

Base: legacy-fairplay-mirroring at d4c069b00386967b0d797ed8e9f5dc6f97168277.

The experimental fixed-deadline capture loop defaults to enabled. For an A/B
comparison with the previous capture scheduling, launch the same executable from
PowerShell with `$env:RUSTPLAY_FIXED_PACING="0"` (old mode) or `"1"` (new mode).
Exit RustPlay fully between runs. Keep 1080p60, bitrate, display and receiver
configuration identical. No changes to FairPlay, TCP, audio or H.264 queue
reference-chain policy.

The portable build is a CI artifact, not a published release. Unzip to a new
directory. Use the same portable settings for both tests.

Every five seconds, the log contains "UxPlay latency stats (session averages)".
FPS and encoded FPS are interval rates; all age and write averages and maxima
are cumulative since stream start. Units are microseconds. Capture age measures
the latest DXGI present/mouse timestamp to capture completion for fresh frames
only. Encoder age is time from sender PTS assignment after capture to encoded
output; send age extends to beginning of send. Write time includes framing,
encryption and TCP write completion, not receiver arrival or display. These
metrics are not additive. Repeated frames are excluded from capture age but
included in encoder and send age. Compare visible latency separately using
simultaneous photographs of the source and TV. The experimental pacing behavior
needs validation on real Windows hardware; the CI runner cannot prove latency.
