# Discovery tasks and reference claims

Choose a starting document before inspecting any maps. Confirm that the winning passage covers the premise. Rank may change when changing corpora, so use the identical response within each comparison.

| Query | Starting source key or ID | Follow-up evidence sought |
| --- | --- | --- |
| pg-locking | pg-transaction-iso | Different source explaining when row locks block or serialize concurrent updates |
| pg-index | pg-indexes-index-only-scans | Distinct evidence about the visibility map or how a covering index can avoid the heap |
| pg-recovery | pg-backup-dump | Physical base backup and WAL replay evidence |
| noaa-reefs | noaa-coral_bleach | Mechanism by which another stressor harms corals or slows recovery |
| noaa-oxygen | noaa-deadzone | Mechanism connecting nutrient input or decomposition to oxygen loss |
| noaa-acid | noaa-acidification | Different evidence about how lower carbonate availability changes shell growth |
| check-pg-pitr | pg-continuous-archiving | Specific prerequisite or step for physical backup and recovery |
| check-pg-heap | pg-indexes-index-only-scans | Mechanism connecting visibility or heap layout to heap visits |
| check-pg-standby | pg-warm-standby | Separate evidence about synchronous acknowledgement or replication durability |
| check-noaa-heat | noaa-coral_bleach | Distinct evidence about heat stress or the conditions for recovery |
| check-noaa-shellfish | noaa-bivalve | Mechanism by which shellfish remove nutrients through filtering or harvest |
| check-noaa-flow | noaa-tides | Physical mechanism for upwelling |
| diag-btree | btree-en | New evidence about avoiding a sort through the order of indexed keys |
| diag-btree-ar | btree-ar | New evidence about bounding an index scan |
| diag-isolation-es | isolation-en | How repeatable read retains a snapshot across statements |
| diag-labor-mixed | labor-en | A separately attributed claim about specialization and productivity |
| diag-lab | lab-founder | Independent statement of the lab's actual location |

Unrelated, check-unrelated and diag-unrelated are no-start controls. Treat similar chunks on those queries as a possible distraction, even when the chunks are mutually coherent.

The authored typed-claim reference has six affirmative document-level relations, frozen before scoring. The two conditional and disputed claims are negative examples for an unconditional edge. Different phrasings of the same bilingual claim still count once per source in this reference.

| Document | Reference relationship |
| --- | --- |
| lab-founder | Harbor Research Lab founded by Nora Benton |
| lab-founder | Nora Benton works for Harbor Research Lab |
| lab-location | Harbor Research Lab located in Cedar Falls |
| lab-location | Nora Benton born in Cedar Falls |
| lab-es | Harbor Research Lab founded by Nora Benton |
| btree-en | B-tree indexes store keys in sorted order |

Review technical concepts separately from named entities. For an extracted relation, preserve the exact cited span and evaluate the qualification using the surrounding passage. A quote located correctly in the document can still misrepresent that document's claim.
