# Time the hyperlink sweep before 0.3.0

2026-12-23

The cap on hyperlinks is on `main` and in no tag yet. A full table is swept once
every quarter of it in new links (`Screen::sweep_links`), and each sweep reads
the runs of every history row, so output that is all new links costs in
proportion to the history's length. Not measured: time it over a long history
before releasing 0.3.0.
