# WHO Child Growth Standards (LMS by day)

L, M and S for each day of age from 0 to 1826 (five years), by sex:

| File | Indicator | Unit of M |
| --- | --- | --- |
| `weight_for_age.csv` | weight-for-age | kg |
| `length_for_age.csv` | length-for-age (lying down) before day 731, height-for-age from day 731 | cm |
| `head_for_age.csv` | head circumference-for-age | cm |

Source: the WHO `anthro` package, `data-raw/growthstandards/{weianthro,lenanthro,hcanthro}.txt`
(github.com/WorldHealthOrganization/anthro, commit 8b30b3581e, 2025-08-22). Sex 1 is `male`, 2 is `female`.

Checked on 2026-11-24 against the WHO's published "percentiles: expanded tables" (xlsx, who.int):
every L, M and S for days 0 to 1826 matches. The percentile values in those tables at 12 ages
are the test vectors in `backend/tests/data/who_percentiles.csv`.

The WHO standards are © World Health Organization, licensed CC BY-NC-SA 3.0 IGO. This app is
for one household's private use.

The backend embeds these files at build time (`domain/growth.rs`); nothing reads them at run time.
