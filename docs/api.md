# Pulse RPC and read contract

This is the shared Supabase surface for live clients. The Flutter apps in
`mobile/` use the identity/workspace, shipment/order read, and driver assignment
contracts described below; customer booking and provider ingestion are not yet
implemented in the mobile client. This table is the contract: the parameter
names and types below are the Postgres signatures in `supabase/migrations`, so
a client that matches this file matches the database. Anything a client is
tempted to compute itself is listed at the bottom as **server-derived** — do not
reimplement it.

## Rust PostgreSQL transition

The Rust service can use a native SQLx/PostgreSQL path for `GET /api/businesses`,
`GET /api/businesses/{business_id}/members`, and `GET /api/orders`. Set
`DATABASE_URL` (or `SUPABASE_DB_URL`) alongside `SUPABASE_URL` and
`SUPABASE_ANON_KEY` to enable it. The database connection must be allowed to
assume the `authenticated` role. Requests validate the bearer token with
Supabase Auth and run these reads with the verified user claims so PostgreSQL
RLS remains authoritative.

This is an incremental migration, not a full database cutover: other Rust
service reads and writes still use the Supabase REST adapter. Keep database
credentials server-side and do not point production traffic at the native path
until it has been tested against the deployed schema and RLS policies.

Calling convention: `POST {SUPABASE_URL}/rest/v1/rpc/<name>` with the user's
`Authorization: Bearer <access_token>`, `apikey`, `Content-Type: application/json`,
and a JSON body whose keys are the `p_*` parameter names. Reads are
`GET {SUPABASE_URL}/rest/v1/<table>?<filters>&select=<columns>`; RLS decides which
rows come back, so an empty list is a legitimate answer, never a reason to fall
back to bundled data.

## Identity and workspace

| RPC | Parameters | Returns | Fails when |
|---|---|---|---|
| `create_business` | `p_name text`, `p_city?`, `p_country_code?`, `p_timezone?`, `p_currency?` | `businesses` | name shorter than 2 chars; unauthenticated |
| `invite_worker` | `p_business_id uuid`, `p_email text`, `p_role business_role`, `p_display_name?`, `p_phone_e164?` | `business_invitations` | caller cannot operate; inviting `owner`; non-owner inviting `admin`; malformed email |
| `accept_invitation` | `p_code text` | `business_members` | code unknown; already consumed; expired; issued to a different email/phone |
| `current_business_ids` | – | set of uuid | – |
| `register_device` | `p_push_token text`, `p_platform text`, `p_app_version?` | `devices` | unauthenticated |

Reads: `businesses`, `business_members`, `business_invitations` (staff only),
`profiles`.

## Orders

| RPC | Parameters | Returns | Fails when |
|---|---|---|---|
| `create_delivery_order` | `p_business_id`, `p_customer_name`, `p_customer_phone`, `p_pickup_text`, `p_destination_text`, `p_description?`, `p_parcel_details?`, `p_service_type?`, `p_price_amount?`, `p_payment_method?`, `p_scheduled_at?` | `orders` | caller cannot operate; phone not E.164; pickup or destination under 3 chars |
| `create_delivery_order_with_locations` | `create_delivery_order` parameters plus `p_pickup_latitude?`, `p_pickup_longitude?`, `p_destination_latitude?`, `p_destination_longitude?` | `orders` linked to optional real `locations` | same creation checks; coordinate pairs must be complete and in valid ranges |
| `assign_driver` | `p_order_id`, `p_driver_id`, `p_assignment_type?`, `p_scheduled_start?`, `p_notes?` | `driver_assignments` | caller cannot operate; order not assignable; driver outside this business |
| `cancel_assignment` | `p_assignment_id`, `p_reason?` | `void` | caller cannot operate; assignment no longer current |
| `respond_to_assignment` | `p_assignment_id`, `p_accept boolean`, `p_reason?` | `driver_assignments` | caller is not that driver |
| `record_delivery_attempt` | `p_order_id`, `p_event delivery_event`, `p_note?` | `void` | neither the assigned driver nor staff |
| `capture_proof_of_delivery` | `p_order_id`, `p_delivered_to_name`, `p_signature_url?`, `p_photo_url?`, `p_otp_code?` | `orders` | not assigned driver; no artefact captured; OTP missing or wrong when required |
| `set_driver_availability` | `p_status driver_status`, `p_driver_id?` | `drivers` | driver changing someone else's status; staff without rights; no driver profile linked to account |
| `record_shipment_event` | `p_pulse_shipment_id text`, `p_event_type text`, `p_source_type text`, `p_idempotency_key text`, `p_source_reference?`, `p_occurred_at?`, `p_location?`, `p_latitude?`, `p_longitude?`, `p_evidence_refs?`, `p_metadata?` | `pulse_shipment_events` | caller cannot operate the carrier/originator workspace; unsupported event/source; invalid coordinates/evidence; idempotency key reused for a different event |
| `mark_notification_read` | `p_notification_id uuid` | `boolean` | notification is missing or caller is neither its recipient nor a workspace operator |

Reads: `orders` (embedded `customers`, `locations`, `driver_assignments`),
`order_status_history` (append-only, ordered by `occurred_at`),
`driver_assignments`, `assignment_events`, `drivers`, `customers`, `vehicles`,
`locations`, `pulse_shipments`, `pulse_shipment_events`.

Every order is linked to an immutable `PLS-<country>-<sequence>` identifier.
Order status history is mirrored into the shipment timeline by database triggers.
Those first-party events are marked `verified`; events submitted through
`record_shipment_event` are marked `provider_reported` (partner app/facility
scan) or `pending_review` (manual entry) and never change the order status.
Every event requires an idempotency key. Provider API/webhook source types are
reserved for trusted server-side ingestion, not this authenticated RPC. Event
rows are append-only and visible only to order participants and the vendor that
originated the offer.

### Partner portal HTTP reads

The Python service forwards the signed-in user's token to Supabase and does not
elevate shipment reads:

| Route | Purpose |
|---|---|
| `GET /api/shipments?business_id=<uuid>&limit=25&offset=0&q=<PLS-id>&status=<state>` | Paginated workspace passport list; search matches the canonical shipment ID. |
| `GET /api/shipments/<shipment-row-uuid>` | Shipment summary, minimal order fields and up to the latest 500 events in chronological order. |
| `GET /api/carriers?p_search=<name>&p_city=<city>` | Existing vendor-only carrier directory RPC. |
| `GET /api/offers?business_id=<uuid>` | Existing RLS-filtered sent/received offers. |

Shipment responses are returned only when Supabase RLS permits them; a missing
or invisible shipment is a 404. The portal lets an operator record a manual event
with an idempotency key. It does not let browser input claim a provider/facility
source, make a manual event verified, or change canonical order status. The
carrier directory and offer creation remain backed by the existing
`browse_carriers` and `create_delivery_offer` database functions.

## Status transitions (server-derived)

Legal edges are exactly `public.order_transition_edges()` (migration `0006`):

- `draft → requested | cancelled`
- `requested → under_review | assigned | cancelled`
- `under_review → quoted | accepted | assigned | cancelled`
- `quoted → awaiting_customer_approval | accepted | assigned | cancelled`
- `awaiting_customer_approval → accepted | cancelled`
- `accepted → assigned | cancelled`
- `assigned → driver_accepted | under_review (reassignment) | cancelled`
- `driver_accepted → driver_arrived | at_pickup | under_review | cancelled`
- `driver_arrived → at_pickup | pickup_attempt_failed | cancelled`
- `at_pickup → picked_up | pickup_attempt_failed | cancelled`
- `pickup_attempt_failed → driver_arrived | at_pickup | failed | cancelled`
- `picked_up → in_transit | cancelled`
- `in_transit → arrival_attempted | delivered | failed | cancelled`
- `arrival_attempted → delivered | in_transit | failed | cancelled`
- `delivered → completed`
- `completed`, `cancelled`, `failed` are terminal.

Division of labour (`status_requires_driver()` + `guard_order_status_change`):

- Execution stages (`driver_accepted`, `driver_arrived`, `at_pickup`,
  `pickup_attempt_failed`, `picked_up`, `in_transit`, `arrival_attempted`,
  `delivered`) require the **assigned** driver when the caller is a driver.
- Dispatch and commercial stages (`requested`, `under_review`, `quoted`,
  `accepted`, `assigned`, `cancelled`, `completed`) are staff-only: a driver
  calling them is refused with `42501`.
- Re-applying the status an order already has succeeds as a **no-op**, which is
  what makes an offline replay safe.
- Any other request returns `45000` with a sentence written for operators
  (`illegal order transition in_transit -> completed`) — render it, do not retry
  blindly.

## Money, ratings, references (never client-computed)

- `order_reference`: allocated by locked per-business-per-year sequences, format
  `ORD-YYYY-00001`.
- `average_rating`, `completed_order_count`: recomputed by triggers from real
  feedback and real completions; NULL/0 until such events exist.
- `payment_attempts.status`: only moves on a real provider response or an
  explicit staff confirmation of cash/bank transfer; `provider` stays `manual`
  until a provider is wired.
- `notifications.status`: `skipped` with `failure_reason` while no provider
  credential exists.
- `notifications` also records in-app notices for order creation/status changes.
  Their read receipts are per signed-in user; `mark_notification_read` stores an
  acknowledgement without changing delivery/provider status.

The partner portal reads `GET /api/notifications?business_id=<uuid>`. Each row
includes `is_read`, derived from the signed-in user's `notification_reads` row;
workspace operators may see shared notices, while recipients may see their own.
The notification bell refreshes every 30 seconds. Selecting an unread notice
records its read receipt before navigating to the shipment list.

## Realtime

Subscribed tables: `orders`, `driver_assignments`, `assignment_events`,
`notifications`. Filter by `business_id` client-side for display; RLS already
limits what the socket can deliver.

## Platform administrator RPCs

The standalone `admin-web/` application uses the Supabase Auth password and
refresh-token endpoints, then calls these RPCs directly with the user's JWT and
the public anon key:

| RPC | Purpose | Authorization / returned data |
|---|---|---|
| `platform_admin_overview` | Counts of platform organisations by review/account status | Requires trusted `app_metadata.platform_admin`; aggregate counts only |
| `platform_admin_organisations` | Organisation profile and verification metadata | Requires platform-admin claim; no orders, shipments, drivers, customers, or partner evidence |
| `platform_admin_review_business` | Record verification review and activate/suspend a platform account | Requires platform-admin claim; writes reviewer/source/method/limitations and an immutable admin audit entry |
| `platform_admin_recent_actions` | Latest platform administration events | Requires platform-admin claim; returns platform review actions only |

Assign platform-admin claims only from a trusted server-side process. A
platform-admin claim is deliberately not treated as partner membership and does
not bypass partner RLS. A successful sign-in without the claim is rejected by
the first protected RPC. A verification status of `verified` requires a
non-empty method, source, limitations, reviewer, and timestamp; it records a
manual decision and does not assert independent certification.

## Error rendering

Supabase returns `{"code": "...", "message": "..."}`. The `message` is authored
for humans in the migrations, so show it. Never substitute a generic failure
string for a specific one the database already explained.
