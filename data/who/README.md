# WHO Child Growth Standards

The growth charts use the WHO Child Growth Standards: L, M and S for each day of age from
0 to 1826 (five years), by sex. They aren't stored in this repository. `fetch.sh` (or
`just who`) downloads them from the WHO's [anthro](https://github.com/WorldHealthOrganization/anthro)
repository at a fixed commit and checks their SHA-256; the Docker build does the same.

| File | Indicator | Unit of M |
| --- | --- | --- |
| `weianthro.txt` | weight-for-age | kg |
| `lenanthro.txt` | length-for-age (lying down) before day 731, height-for-age from day 731 | cm |
| `hcanthro.txt` | head circumference-for-age | cm |

They're tab-separated, `sex age l m s`, with sex 1 for male and 2 for female. The backend
embeds them in the server binary at build time (`backend/src/domain/growth.rs`).

Checked on 2026-11-24 against the WHO's published "percentiles: expanded tables": every L,
M and S for days 0 to 1826 matches. The percentiles in those tables at 12 ages are the test
vectors in `backend/tests/data/who_percentiles.csv`.

## Licence

The WHO Child Growth Standards are © World Health Organization and licensed
[CC BY-NC-SA 3.0 IGO](https://creativecommons.org/licenses/by-nc-sa/3.0/igo/): they may be
used and shared for non-commercial purposes, with attribution. This licence, not the
project's MIT licence, covers these tables, the test vectors taken from them, and the
copies embedded in built binaries and images.
