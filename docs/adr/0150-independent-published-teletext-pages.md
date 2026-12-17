# ADR 0150: Independent published pages during a TV-guide outage

## Status

Proposed

## Implementation

Implemented (2026-12-13). See the guide maintenance and Hybrid receiver
regressions in [TEST.md](../../TEST.md).

## Context

A channel can publish its own pages and a programme guide together. The
guide's qualification expires at a programme boundary or at the last-good
limit. With one indivisible output, this also removes unrelated pages. A
subsequent edit to the library has no publication authority. Older guide jobs
also have a review flag that does not distinguish an expired capture from
invalid content.

## Decision

Amend [ADR 0121](0121-teletext-pages-transport-and-addon-contract.md) only
for independent host pages in an authorized mixed guide publication. Preserve
the original dynamic deadline, including the earlier of the role boundary
and 15 minutes from the first failure. Never renew it on retry or recheck.

* Reopen the bounded, digest-checked manual original and verify the selected
  manual or runtime artifact, including its encoding fingerprint. Read host
  membership from that original for both base and effective selections.
  Never consult later assignments as a source of page content.
* Exclude an entire page rotation when any subpage contains dynamic fields.
  As of 2026-12-16, remove unavailable navigation targets from the temporary
  service only. A shortcut to a missing page or exact subpage cannot withdraw
  an otherwise independent page. Preserve each remaining key and destination.
  The next full service restores the original navigation without writing the
  temporary version to storage.
* Select the original entry if retained, then page 100, then the lowest
  address. Validate, compose and encode the remaining service with the native
  limits and lifecycle checks. Require identical inventory records for retained
  pages, matching magazine data and identical units except for X/27/0. Only
  clearing individual shortcuts to the unused value or omitting the empty
  links packet is permitted. A mismatch fails closed. Keep all stored
  designs, overrides, resource definitions and publication pointers intact.
* Confirm the same seed, current revision, snapshot, selection, enabled
  channel and publication again in storage. Static confirmation carries no
  guide authority. Switch on a lost source proof even when the background
  observer has yet to record a failure. A live output may also switch up to
  two seconds early to allow atomic replacement before expiry. Continue fencing Scripted scope
  and package identity. Reconfirm each successor before restoring its full
  carousel and descriptor. Use normal transport admission, PMT versioning,
  pacing and actual output acknowledgements. Withdraw if no safe service
  can be confirmed or transport cannot support it.
* Rotate due work by immutable seed ID before decoding or claiming a job.
  Retain one coordinator and the shared work limit. Defer an inactive scope
  or a failed admission with a conditional one-minute delay. Preserve the
  existing one-minute change debounce and five-minute healthy refresh bound
  subject to capacity. Only the current lease owner can complete work.
* Retry capture changes, transient source or storage failures and bounded
  worker failures. Keep editorial, selection and validation conflicts under
  review. Never infer the historical reason from a review flag. An explicit
  operator recheck queues a single version-checked attempt through the
  normal worker. Keep the last failure time nullable on upgrade.

A new automatic capture follows the current supported page language. The host
validates that locale against the captured inputs. The transaction verifies
the context digest including the language setting again before promotion.
The original ordered channel selection and time zone remain fixed. A language
change during preparation still invalidates that attempt.

## Consequences

The fallback requires no additional page store or background producer.
Reconstruction consumes normal bounded work. A lost authorization, unsafe
document, insufficient capacity or inability to meet the deadline can still
interrupt the track. Availability and actual transmission have separate
indicators. Enhanced acceptance and platform deferrals remain unchanged.

## Alternatives Considered

Extending the guide deadline could show the wrong programme. Rebuilding
from the editable library could publish a draft. Clearing all review flags
could repeatedly run permanently invalid jobs.

## References

* [Published guide recovery and output](../../crates/ersatzrs-web/src/transport/iptv/teletext_selected_output.rs)
* [Independent page validation](../../crates/ersatzrs-web/src/host/teletext_guide_refresh_native/static_pages.rs)
* [Operator status](../reference/teletext-admin-ux.md)
