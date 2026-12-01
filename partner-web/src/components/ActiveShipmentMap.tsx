import { useEffect, useRef, useState } from 'react'
import L from 'leaflet'
import 'leaflet/dist/leaflet.css'
import type { Shipment, ShipmentEvent } from '../lib/api'

interface ActiveShipmentMapProps {
  shipments: Shipment[]
  height?: string
}

export function ActiveShipmentMap({ shipments, height = '350px' }: ActiveShipmentMapProps) {
  const mapRef = useRef<HTMLDivElement>(null)
  const mapInstanceRef = useRef<L.Map | null>(null)
  const shipmentLayersRef = useRef<L.LayerGroup | null>(null)
  const [hasCoordinates, setHasCoordinates] = useState(false)

  useEffect(() => {
    if (!mapRef.current) return

    if (!mapInstanceRef.current) {
      mapInstanceRef.current = L.map(mapRef.current, {
        zoomControl: true,
      }).setView([6.5244, 3.3792], 11)

      L.tileLayer('https://{s}.tile.openstreetmap.org/{z}/{x}/{y}.png', {
        maxZoom: 19,
        attribution:
          '&copy; <a href="https://www.openstreetmap.org/copyright">OpenStreetMap contributors</a>',
      }).addTo(mapInstanceRef.current)
      shipmentLayersRef.current = L.layerGroup().addTo(mapInstanceRef.current)
    }

    const map = mapInstanceRef.current
    const timer = setTimeout(() => {
      map.invalidateSize()
    }, 150)

    return () => {
      clearTimeout(timer)
      map.remove()
      mapInstanceRef.current = null
      shipmentLayersRef.current = null
    }
  }, [])

  useEffect(() => {
    const map = mapInstanceRef.current
    const layers = shipmentLayersRef.current
    if (!map || !layers) return

    layers.clearLayers()
    const bounds: L.LatLng[] = []

    for (const shipment of shipments) {
      const events = (shipment.events ?? [])
        .filter(isVerifiedCoordinateEvent)
        .sort(
          (left, right) =>
            Date.parse(left.occurred_at) - Date.parse(right.occurred_at),
        )
      const shipmentPoints: L.LatLng[] = []

      for (const event of events) {
        const point = L.latLng(event.latitude!, event.longitude!)
        shipmentPoints.push(point)
        bounds.push(point)

        const marker = L.circleMarker(point, {
          radius: 9,
          fillColor: shipment.current_status === 'delivered'
            ? '#10b981'
            : shipment.current_status === 'failed'
              ? '#ef4444'
              : '#14958e',
          color: '#ffffff',
          weight: 2.5,
          opacity: 1,
          fillOpacity: 0.95,
        })
        marker.bindPopup(createShipmentPopup(shipment, event))
        marker.addTo(layers)
      }

      if (shipmentPoints.length > 1) {
        L.polyline(shipmentPoints, {
          color: '#14958e',
          weight: 3,
          opacity: 0.7,
          dashArray: '6 6',
        }).addTo(layers)
      }
    }

    setHasCoordinates(bounds.length > 0)
    if (bounds.length === 1) {
      map.setView(bounds[0], 14)
    } else if (bounds.length > 1) {
      map.fitBounds(L.latLngBounds(bounds), { padding: [50, 50], maxZoom: 14 })
    } else {
      map.setView([6.5244, 3.3792], 11)
    }
    const timer = setTimeout(() => map.invalidateSize(), 150)
    return () => clearTimeout(timer)
  }, [shipments])

  return (
    <div style={{ width: '100%', height, borderRadius: 'var(--r-lg)', overflow: 'hidden', border: '1px solid var(--border)', position: 'relative', zIndex: 1 }}>
      <div ref={mapRef} style={{ width: '100%', height: '100%' }} />
      {!hasCoordinates && (
        <div
          role="status"
          style={{
            position: 'absolute',
            inset: '12px 12px auto',
            zIndex: 500,
            margin: '0 auto',
            width: 'fit-content',
            maxWidth: 'calc(100% - 24px)',
            padding: '8px 12px',
            borderRadius: 6,
            background: 'rgba(255,255,255,0.94)',
            color: '#52616b',
            fontSize: 12,
            textAlign: 'center',
          }}
        >
          No verified GPS coordinates have been recorded yet.
        </div>
      )}
    </div>
  )
}

function isVerifiedCoordinateEvent(
  event: ShipmentEvent,
): event is ShipmentEvent & { latitude: number; longitude: number } {
  return (
    event.verification_status === 'verified' &&
    typeof event.latitude === 'number' &&
    Number.isFinite(event.latitude) &&
    event.latitude >= -90 &&
    event.latitude <= 90 &&
    typeof event.longitude === 'number' &&
    Number.isFinite(event.longitude) &&
    event.longitude >= -180 &&
    event.longitude <= 180
  )
}

function createShipmentPopup(shipment: Shipment, event: ShipmentEvent): HTMLElement {
  const popup = document.createElement('div')
  popup.style.fontFamily = 'inherit'
  popup.style.fontSize = '13px'
  popup.style.lineHeight = '1.5'

  const reference = document.createElement('strong')
  reference.textContent = shipment.pulse_shipment_id || shipment.id
  popup.append(reference, document.createElement('br'))

  const location = document.createElement('span')
  location.textContent = event.location || event.event_type.replace(/_/g, ' ')
  popup.append(location, document.createElement('br'))

  const passport = document.createElement('a')
  passport.href = `#/app/shipments/${encodeURIComponent(shipment.id)}`
  passport.textContent = 'Open passport'
  popup.append(passport)

  return popup
}
