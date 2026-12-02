import { useState, type FormEvent } from 'react'
import { Link, useNavigate } from 'react-router-dom'
import { ApiError, operations, type Order } from '../lib/api'
import { useAction } from '../state/useQuery'
import { useSession } from '../state/session'
import { Banner, PageHeader, Panel } from '../components/ui'
import { AddressInput, type AddressCandidate } from '../components/AddressInput'
import { PulseMap, type PulseMapMarker } from '../maps/PulseMap'

/**
 * Create shipment — a guided multi-step form rather than one long wall of inputs.
 *
 * Two rules govern the submit path. Success is only ever reported when the
 * database actually returned a created order, and entered values are kept in
 * component state so going back a step does not lose the user's work. Postgres
 * owns every rule about what is genuinely valid; this form only checks what a
 * browser can check on its own.
 */

interface Draft {
  customer_name: string
  customer_phone: string
  pickup_text: string
  destination_text: string
  pickup_latitude: number | null
  pickup_longitude: number | null
  destination_latitude: number | null
  destination_longitude: number | null
  description: string
  service_type: string
  price_amount: string
}

const EMPTY: Draft = {
  customer_name: '',
  customer_phone: '',
  pickup_text: '',
  destination_text: '',
  pickup_latitude: null,
  pickup_longitude: null,
  destination_latitude: null,
  destination_longitude: null,
  description: '',
  service_type: 'delivery',
  price_amount: '',
}

const STEPS = [
  'Shipment details',
  'Pickup & destination',
  'Sender & recipient',
  'Service & price',
  'Review',
] as const

export function CreateShipmentPage() {
  const { activeBusiness } = useSession()
  const navigate = useNavigate()
  const [step, setStep] = useState(0)
  const [draft, setDraft] = useState<Draft>(EMPTY)
  const [created, setCreated] = useState<Order | null>(null)
  const [mapTarget, setMapTarget] = useState<'pickup' | 'destination'>('pickup')

  const submit = useAction(async () => {
    const result = await operations.createOrder({
      p_business_id: activeBusiness!.id,
      p_customer_name: draft.customer_name.trim(),
      p_customer_phone: draft.customer_phone.trim(),
      p_pickup_text: draft.pickup_text.trim(),
      p_destination_text: draft.destination_text.trim(),
      p_pickup_latitude: draft.pickup_latitude,
      p_pickup_longitude: draft.pickup_longitude,
      p_destination_latitude: draft.destination_latitude,
      p_destination_longitude: draft.destination_longitude,
      p_description: draft.description.trim() || null,
      p_service_type: draft.service_type,
      p_price_amount: draft.price_amount.trim() ? Number(draft.price_amount) : null,
    })
    const raw = result as unknown as Order
    const row = Array.isArray(result) ? (result[0] as unknown as Order) : raw
    if (!row || !row.id) {
      throw new ApiError(
        502,
        'The service did not return the created shipment.',
        'supabase',
        null,
      )
    }
    return row
  })

  function set<K extends keyof Draft>(key: K, value: Draft[K]) {
    setDraft((d) => ({ ...d, [key]: value }))
  }

  function setAddress(
    address: 'pickup' | 'destination',
    value: string,
    candidate?: AddressCandidate,
  ) {
    setDraft((current) => ({
      ...current,
      [`${address}_text`]: value,
      [`${address}_latitude`]: candidate?.lat ?? null,
      [`${address}_longitude`]: candidate?.lng ?? null,
    }))
  }

  function setMapPoint(point: { lng: number; lat: number }) {
    setDraft((current) => ({
      ...current,
      [`${mapTarget}_latitude`]: point.lat,
      [`${mapTarget}_longitude`]: point.lng,
    }))
  }

  const locationMarkers: PulseMapMarker[] = [
    ...(draft.pickup_latitude !== null && draft.pickup_longitude !== null
      ? [{
          id: 'pickup',
          lat: draft.pickup_latitude,
          lng: draft.pickup_longitude,
          label: 'Pickup',
          color: '#176b64',
        }]
      : []),
    ...(draft.destination_latitude !== null && draft.destination_longitude !== null
      ? [{
          id: 'destination',
          lat: draft.destination_latitude,
          lng: draft.destination_longitude,
          label: 'Destination',
          color: '#b3261e',
        }]
      : []),
  ]

  const stepValid = (() => {
    switch (step) {
      case 1:
        return draft.pickup_text.trim().length > 2 && draft.destination_text.trim().length > 2
      case 2:
        return (
          draft.customer_name.trim().length > 1 &&
          /^\+[1-9]\d{6,14}$/.test(draft.customer_phone.trim())
        )
      case 3:
        return draft.price_amount === '' || Number(draft.price_amount) >= 0
      default:
        return true
    }
  })()

  async function onSubmit(e: FormEvent) {
    e.preventDefault()
    if (step < STEPS.length - 1) {
      if (stepValid) setStep((s) => s + 1)
      return
    }
    const row = await submit.run()
    if (row) setCreated(row)
  }
if (created) {
    return (
      <>
        <PageHeader title="Shipment created" description="The order exists in Postgres." />
        <Panel>
          <Banner tone="success" title="Created">
            The database accepted this order and returned its real reference.
          </Banner>
          <dl className="deflist">
            <div>
              <dt>Reference</dt>
              <dd className="mono">{created.reference}</dd>
            </div>
            <div>
              <dt>Status</dt>
              <dd>{created.status}</dd>
            </div>
            <div>
              <dt>Order id</dt>
              <dd className="mono">{created.id}</dd>
            </div>
          </dl>
          <div className="row-actions">
            <button
              type="button"
              className="btn btn--primary"
              onClick={() => navigate('/app/shipments')}
            >
              View all shipments
            </button>
            <button
              type="button"
              className="btn btn--secondary"
              onClick={() => {
                setCreated(null)
                setDraft(EMPTY)
                setStep(0)
              }}
            >
              Create another
            </button>
          </div>
        </Panel>
      </>
    )
  }

  return (
    <>
      <PageHeader
        eyebrow={activeBusiness?.name ?? 'Workspace'}
        title="Create shipment"
        description="Five short steps. Nothing is saved until the final confirmation."
        actions={
          <Link to="/app/shipments" className="btn btn--secondary">
            Cancel
          </Link>
        }
      />

      <ol className="steps">
        {STEPS.map((label, i) => (
          <li
            key={label}
            className={`steps__item ${i === step ? 'is-current' : ''} ${
              i < step ? 'is-done' : ''
            }`}
            aria-current={i === step ? 'step' : undefined}
          >
            <span className="steps__num">{i < step ? '✓' : i + 1}</span>
            <span className="steps__label">{label}</span>
          </li>
        ))}
      </ol>

      <Panel>
        {submit.error ? (
          <Banner tone="critical" title="The shipment was not created">
            {submit.error.message}
          </Banner>
        ) : null}

        <form onSubmit={onSubmit} noValidate>
          {step === 0 ? (
            <p className="lead">
              This shipment will be created inside{' '}
              <strong>{activeBusiness?.name ?? 'your workspace'}</strong>. Continue to enter
              the route.
            </p>
          ) : null}

          {step === 1 ? (
            <div className="grid grid--2">
              <AddressInput
                id="pickup"
                label="Pickup address"
                value={draft.pickup_text}
                onChange={(v) => setAddress('pickup', v)}
                onSelect={(candidate) => setAddress('pickup', candidate.label, candidate)}
                placeholder="Start typing a street, landmark or area"
                required
              />
              <AddressInput
                id="destination"
                label="Destination address"
                value={draft.destination_text}
                onChange={(v) => setAddress('destination', v)}
                onSelect={(candidate) => setAddress('destination', candidate.label, candidate)}
                placeholder="Start typing a street, landmark or area"
                required
              />
              <div className="field field--full">
                <label>Pin exact locations</label>
                <p className="field__hint">
                  Choose a point on the map or select a geocoded address suggestion.
                  Coordinates are saved only when you choose them.
                </p>
                <div className="row-actions">
                  <button
                    type="button"
                    className={`btn ${mapTarget === 'pickup' ? 'btn--primary' : 'btn--secondary'}`}
                    onClick={() => setMapTarget('pickup')}
                  >
                    {draft.pickup_latitude === null ? 'Set pickup pin' : 'Move pickup pin'}
                  </button>
                  <button
                    type="button"
                    className={`btn ${mapTarget === 'destination' ? 'btn--primary' : 'btn--secondary'}`}
                    onClick={() => setMapTarget('destination')}
                  >
                    {draft.destination_latitude === null ? 'Set destination pin' : 'Move destination pin'}
                  </button>
                </div>
                <PulseMap
                  height="300px"
                  markers={locationMarkers}
                  onClick={setMapPoint}
                  attribution
                />
                <span className="field__hint" role="status">
                  Tap the map to set the {mapTarget} pin.
                  {mapTarget === 'pickup'
                    ? draft.pickup_latitude !== null
                      ? ` Selected: ${draft.pickup_latitude.toFixed(5)}, ${draft.pickup_longitude?.toFixed(5)}`
                      : ''
                    : draft.destination_latitude !== null
                      ? ` Selected: ${draft.destination_latitude.toFixed(5)}, ${draft.destination_longitude?.toFixed(5)}`
                      : ''}
                </span>
              </div>
              <div className="field field--full">
                <label htmlFor="description">Description / contents</label>
                <textarea
                  id="description"
                  className="input"
                  rows={3}
                  value={draft.description}
                  onChange={(e) => set('description', e.target.value)}
                />
              </div>
            </div>
          ) : null}

          {step === 2 ? (
            <div className="grid grid--2">
              <div className="field">
                <label htmlFor="customer">Customer name</label>
                <input
                  id="customer"
                  className="input"
                  value={draft.customer_name}
                  onChange={(e) => set('customer_name', e.target.value)}
                  required
                />
              </div>
              <div className="field">
                <label htmlFor="phone">Customer phone</label>
                <input
                  id="phone"
                  className="input"
                  value={draft.customer_phone}
                  onChange={(e) => set('customer_phone', e.target.value)}
                  type="tel"
                  inputMode="tel"
                  placeholder="+2348012345678"
                  aria-describedby="phone-hint"
                  required
                />
                <span className="field__hint" id="phone-hint">
                  Use international E.164 format, for example +2348012345678.
                </span>
              </div>
            </div>
          ) : null}

          {step === 3 ? (
            <div className="grid grid--2">
              <div className="field">
                <label htmlFor="service">Service</label>
                <select
                  id="service"
                  className="input"
                  value={draft.service_type}
                  onChange={(e) => set('service_type', e.target.value)}
                >
                  {/* These are the four values migration 0018 permits on
                      `orders.service_type`. The list used to offer standard /
                      express / same_day, none of which the check constraint
                      accepts, so every one of those shipments was rejected by
                      Postgres. `delivery` and `moving` are the same lifecycle —
                      the database has one state machine — so "what kind of job is
                      this" is carried by the type, not by a second workflow. */}
                  <option value="delivery">Delivery — a parcel or courier job</option>
                  <option value="moving">Moving — household or office relocation</option>
                  <option value="errand">Errand — document, key or small item</option>
                  <option value="freight">Freight — pallet, bulk or cargo</option>
                </select>
              </div>
              <div className="field">
                <label htmlFor="price">Price</label>
                <input
                  id="price"
                  className="input"
                  type="number"
                  min="0"
                  step="0.01"
                  value={draft.price_amount}
                  onChange={(e) => set('price_amount', e.target.value)}
                />
                <span className="field__hint">
                  Left blank, the database stores no price rather than zero.
                </span>
              </div>
            </div>
          ) : null}

          {step === 4 ? (
            <dl className="deflist deflist--review">
              <div>
                <dt>Customer</dt>
                <dd>{draft.customer_name || '—'}</dd>
              </div>
              <div>
                <dt>Pickup</dt>
                <dd>{draft.pickup_text || '—'}</dd>
              </div>
              <div>
                <dt>Destination</dt>
                <dd>{draft.destination_text || '—'}</dd>
              </div>
              <div>
                <dt>Service</dt>
                <dd>{draft.service_type}</dd>
              </div>
              <div>
                <dt>Price</dt>
                <dd>{draft.price_amount || 'Not set'}</dd>
              </div>
            </dl>
          ) : null}

          <div className="row-actions">
            <button
              type="button"
              className="btn btn--secondary"
              disabled={step === 0}
              onClick={() => setStep((s) => Math.max(0, s - 1))}
            >
              Back
            </button>
            <button
              type="submit"
              className="btn btn--primary"
              disabled={!stepValid || submit.pending}
            >
              {step === STEPS.length - 1
                ? submit.pending
                  ? 'Creating…'
                  : 'Create shipment'
                : 'Continue'}
            </button>
          </div>
        </form>
      </Panel>
    </>
  )
}