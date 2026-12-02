# Pulse Partner Web

The React + TypeScript partner operations workspace. It is a genuine multi-page
application — every work area has its own URL — built on top of the existing
Pulse Python service, which remains the only thing that talks to Supabase.

```
pulse/partner-web/     this app (React 18 + TypeScript + Vite)
pulse/services/        the API it calls (Python, stdlib only)
pulse/supabase/        migrations; the database is the authority
```

## Running it

The service must be running first, because this app has no data of its own.
Use Node.js `>=22.12.0` for the partner app and its Electron packaging toolchain.

```powershell
cd pulse\services
python run.py                 # http://127.0.0.1:8000

cd ..\partner-web
npm install
npm run dev                   # http://127.0.0.1:5173
```

Vite proxies `/api` to `127.0.0.1:8000`, so the browser stays same-origin and no
CORS configuration is needed. `npm run build` produces a static bundle in
`dist/`; `npm run typecheck` runs `tsc --noEmit`.

The MapLibre preview uses a demo style only in development. Set
`VITE_MAP_STYLE_URL` to a licensed or Pulse-hosted style JSON URL in
`partner-web/.env` before building a production bundle. The style URL is public
configuration; do not put provider secrets in frontend variables.

## Windows desktop build

The Electron app uses the same web client and requires the Python service above:

```powershell
# Start the API in one terminal.
cd pulse\services
python run.py

# Start Vite in another terminal.
cd pulse\partner-web
npm run dev

# Start Electron in a third terminal.
npm run electron:dev
```

For a Windows installer, run `npm run electron:package`; the installer is written
under `release/`. The packaged app defaults to the API at
`http://127.0.0.1:8000`; set `PULSE_API_URL` before launching it to use another
service URL. The desktop client is not a standalone backend or offline client.

## The one rule this codebase follows

**Nothing is invented.** The service forwards *your own* bearer token to
Postgres, so row-level security decides what comes back. Consequences that run
through every file:

* an empty list is a real answer and is rendered as an empty state that explains
  what to do next — never padded with sample records;
* a failed request is an `ApiError` with the service's own message and a retry,
  never a silent `[]`, because "no data" and "request failed" look identical on
  screen and mean opposite things;
* money renders only when the backend supplied an amount, with no placeholder;
* integration state comes from `/api/status`, so a provider is shown as
  unconfigured until it genuinely is configured;
* where no endpoint or table exists yet, the route exists and says so, naming
  the reason. A missing link would be worse; fake rows would be worse still.

## Structure

| Path | Purpose |
|---|---|
| `src/lib/api.ts` | The only module that calls `fetch`. Typed, one `ApiError` type. |
| `src/state/session.tsx` | Signed-in user and the active workspace. Tenant scoping lives here. |
| `src/state/useQuery.ts` | One hook keeping `loading` / `error` / `data` strictly separate. |
| `src/styles/tokens.css` | Design tokens: colour, 4px spacing scale, type, motion. |
| `src/styles/app.css` | Composition only; no raw values. |
| `src/components/shell.tsx` | Sidebar, top bar, mobile drawer. |
| `src/components/ui.tsx` | PageHeader, Panel, EmptyState, ErrorState, Skeleton, Banner. |
| `src/components/domain.tsx` | StatusBadge, VerificationBadge, Money, dates, Metric. |
| `src/nav/navConfig.ts` | The route map, in one place. |
| `src/pages/` | One file per work area. |

## What works against live data today

Overview, All shipments, Shipment detail + Shipment Passport, Create shipment,
Dispatch, Drivers, Fleet, Customers, Carrier directory, Offers, Exceptions,
Integrations, Settings, Join a workspace. Warehouse, Moving, International,
Documents, Audit, Payments, Reputation, Reports, Team, Verification and Help are
implemented and read live workspace records — they are read-only views plus the
forms each area genuinely supports.

Write actions available in the browser:

* **Dispatch** — advance an order through any status the database reports as legal
  (`allowed_next`, straight from `/api/board`), and assign a driver from the
  workspace's available list. Postgres still refuses an illegal move and the
  refusal is shown verbatim.
* **Shipment Passport** — record a manual event (`record_shipment_event`). It is
  stored as partner-submitted and stays `pending_review`; it cannot advance the
  order on its own.
* **Fleet** — add a vehicle (`POST /api/vehicles`).
* **Offers** — send an offer to a carrier, accept, decline or withdraw.
* **Team** — invite a teammate; **Join a workspace** redeems the code they were
  sent, so an invitation is no longer a one-way door.
* **Settings** — save the company profile; **Moving** — create a moving request.

## Demo mode

The sidebar has a **Demo mode** switch, off by default and remembered per browser.
While it is on, every page is served from `src/lib/demoData.ts` in the browser and a
warning banner stays visible; nothing is read from or written to the database, and
any write attempt is refused with a message rather than pretending to succeed. It
exists so the whole product can be reviewed with no rows in Postgres. It is not a
seed file and it is not enabled by any URL parameter or environment variable.

## Accessibility notes

Active navigation is signalled by an accent marker, weight **and** colour, never
colour alone. Status badges always carry a text label. The mobile drawer closes
on `Escape`. `prefers-reduced-motion` disables the skeleton shimmer and all
transitions. Every table has a caption, every input a label, and every icon is
decorative with the meaning carried by adjacent text.

## Known gaps

* Global search currently searches canonical shipment references; richer customer,
  order, and address search needs a server-side index and authorization-aware API.
* Notifications show recorded delivery attempts for the selected workspace. There
  is no unread/read state or live push feed yet; those require a persisted
  notification-generation workflow and client subscription.
* Driver accept/decline, delivery attempts, and proof of delivery are in the
  separate Pulser driver app by design, not in the partner dispatch portal.
* PostgreSQL creates each shipment and its verified `CREATED` event transactionally
  when its order is created. Migration `0027` adds optional, user-selected pickup
  and destination coordinates to that live order path; apply pending migrations
  before using the coordinate-aware RPC in a deployed database.
* Production maps and geocoding still need a configured licensed/hosted style and
  an operational mapping provider. Provider credentials and release signing are
  intentionally not fabricated in this repository.