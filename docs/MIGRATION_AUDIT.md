# Migration audit

The owner chose a clean start and reported deleting the local installations. KNOBLER 3.0 starts in a fresh private source tree with an empty data directory. Legacy repositories remain historical design evidence. The owner records the clean-project disposition in D-07 and the private local destination in D-09. [Approved plan](../KNOBLER-3-PLAN.md) · [Owner decisions](DECISIONS.md)

| Legacy material | Disposition |
|---|---|
| Source, role profiles and skills | Use historical findings to design regression tests. Implement the 16 roles confirmed in D-06. |
| Requirement IDs R01–R18 | Retired under D-07. Use the current requirements catalog. |
| Databases, run state, worktrees and credentials | Keep legacy data outside the new data root. Preserve any remaining owner work. Use fresh authentication or pairing as required by the new installation. |
| Historical environment and provider reports | Recheck on the target setup. Use redacted evidence only. |

The historical source audit covered the main snapshot `0e40da271c6f0f2b16cc1580676400f4d051c768` and WIP snapshot `8525e3e11b1ef49f682f03ba21d5deeaadbae553`, as recorded in the approved plan. T05 records the decision from that brief. Live legacy data, backup health and credential rotation were unverified.

T12 and T46 verify backup, restore and format migration of data created by KNOBLER 3.0. The [recovery runbook](RECOVERY.md) describes the evidence needed before switching data roots.
