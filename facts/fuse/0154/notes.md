`littelfuse.com` is on the skip list; primary PDF fetched from Farnell (`05/02/13`, no doc number/rev printed). Mouser returned a JS challenge; TME returned Cloudflare 403.
Primary datasheet p.1 instructs referring to the furnished fuse series datasheet (`0453002.`/`0453005.`) for electrical specs, so `451/453` Series (`Revised: GD. 12/01/25`, from Gocar Electronic) is attached as document `_b`.
`source.csv` includes only `0154002.DR` and `0154005.DR`; p.1 lists catalog stems without `DR` (e.g. `0154002.`), so other variants are not assembled from the p.2 key (p.2 shows examples `015401.5DR`, `015401.5DRT`).
`volts`, `volts_ac`, `cold_ohms`, `melting`, `breaking`, and `opening` come from document `_b` (`B1`-`B2`). `cold_ohms` measured at 10% rated current, 25 C; `melting` I2t calculated at 8 ms.
`opening` at `load=100%` is `4 hours Minimum` (`least=14400 s`); at `load=200%` is `5 sec. Maximum` (`most=5 s`). `drop` is not printed in either document.
`case.csv` uses the `154` OMNI-BLOK fuse+holder assembly (p.2), not the bare `453` fuse (`B4`). `span` `9.73 mm` spans over the outer metal end clips, so `body_across` is `-`; `land_centres` is not printed.
`0154` assembly is read as `fuse` with pins `A`, `B` (`passive`), not standalone holder (`P1`, `P2`).
`revision_b` = `GD` is taken from the `_b` footer `Revised: GD. 12/01/25`.
