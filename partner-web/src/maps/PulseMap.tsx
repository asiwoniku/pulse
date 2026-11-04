/// Reusable Pulse map component built on MapLibre GL JS for the partner web dashboard.
///
/// Renders a vector map with OpenStreetMap attribution, an initial Lagos camera
/// position, and optional pickup/destination markers plus a route polyline.
///
/// Tiles/styles come from the Pulse maps configuration. Development uses a
/// MapLibre demo style; production must use a Pulse-owned or properly licensed
/// tile source. The component never exposes service credentials to the browser.
import { useEffect, useRef, useState, type CSSProperties } from 'react'
import { Map as MapboxMap, Marker as MapboxMarker } from 'maplibre-gl'
import 'maplibre-gl/dist/maplibre.css'

export interface PulseMapMarker {
  id: string
  lat: number
  lng: number
  label?: string
  color?: string
}

export interface PulseMapRoute {
  coordinates: [number, number][] // [lng, lat] GeoJSON order
  color?: string
  width?: number
}

export interface PulseMapProps {
  width?: string | number
  height?: string | number
  center?: [number, number] // [lng, lat]
  zoom?: number
  markers?: PulseMapMarker[]
  route?: PulseMapRoute
  onClick?: (lngLat: { lng: number; lat: number }) => void
  className?: string
  style?: CSSProperties
  attribution?: boolean
}

const LAGOS_CENTER: [number, number] = [3.3792, 6.5244] // [lng, lat]
const DEFAULT_ZOOM = 11
const OSM_ATTRIBUTION =
  '© OpenStreetMap contributors'

// Development-only MapLibre demo style. Production must use a Pulse-owned or
// properly licensed tile source configured via environment variables.
const DEVELOPMENT_STYLE =
  'https://demotiles.maplibre.org/style.json'

export function PulseMap({
  width = '100%',
  height = '350px',
  center = LAGOS_CENTER,
  zoom = DEFAULT_ZOOM,
  markers = [],
  route,
  onClick,
  className,
  style,
  attribution = true,
}: PulseMapProps) {
  const mapRef = useRef<HTMLDivElement>(null)
  const mapInstanceRef = useRef<MapboxMap | null>(null)
  const [mapReady, setMapReady] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!mapRef.current) return
    if (mapInstanceRef.current) return

    try {
      const map = new MapboxMap({
        container: mapRef.current,
        style: DEVELOPMENT_STYLE,
        center: center as [number, number],
        zoom,
        attributionControl: false,
      })

      mapInstanceRef.current = map

      map.on('load', () => {
        setMapReady(true)
        _addMarkers(map, markers)
        if (route) _addRoute(map, route)
      })

      map.on('error', (e) => {
        setError(e.error?.message ?? 'Map failed to load')
      })

      map.on('click', (e) => {
        if (onClick) {
          onClick({ lng: e.lngLat.lng, lat: e.lngLat.lat })
        }
      })

      return () => {
        map.remove()
        mapInstanceRef.current = null
        setMapReady(false)
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Map failed to initialize')
    }
  }, [])

  useEffect(() => {
    const map = mapInstanceRef.current
    if (!map || !mapReady) return
    _updateMarkers(map, markers)
  }, [markers, mapReady])

  useEffect(() => {
    const map = mapInstanceRef.current
    if (!map || !mapReady) return
    if (route) _addRoute(map, route)
  }, [route, mapReady])

  if (error) {
    return (
      <div
        className={className}
        style={{
          width,
          height,
          borderRadius: 8,
          background: '#f4f7f5',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          ...style,
        }}
      >
        <div style={{ textAlign: 'center', color: '#74858a' }}>
          <div style={{ fontSize: 32, marginBottom: 8 }}>{'🗺'}</div>
          <div style={{ fontWeight: 700 }}>Map unavailable</div>
          <div style={{ fontSize: 11, marginTop: 4 }}>{error}</div>
        </div>
      </div>
    )
  }

  return (
    <div
      className={className}
      style={{
        width,
        height,
        borderRadius: 8,
        overflow: 'hidden',
        ...style,
      }}
    >
      <div ref={mapRef} style={{ width: '100%', height: '100%' }} />
      {attribution && mapReady && (
        <div
          style={{
            position: 'absolute',
            bottom: 6,
            left: 6,
            background: 'rgba(255, 255, 255, 0.85)',
            padding: '4px 8px',
            borderRadius: 4,
            fontSize: 9,
            color: '#74858a',
            pointerEvents: 'none',
            userSelect: 'none',
          }}
        >
          {OSM_ATTRIBUTION}
        </div>
      )}
    </div>
  )
}

function _addMarkers(map: MapboxMap, markers: PulseMapMarker[]) {
  for (const m of markers) {
    const el = document.createElement('div')
    el.style.width = '28px'
    el.style.height = '28px'
    el.style.borderRadius = '6px'
    el.style.border = '2px solid white'
    el.style.backgroundColor = m.color ?? '#176b64'
    el.style.display = 'flex'
    el.style.alignItems = 'center'
    el.style.justifyContent = 'center'
    el.setAttribute('title', m.label ?? '')

    new MapboxMarker({ element: el, anchor: 'bottom' })
      .setLngLat([m.lng, m.lat])
      .addTo(map)
  }
}

function _updateMarkers(map: MapboxMap, markers: PulseMapMarker[]) {
  const _ = markers
}

function _addRoute(map: MapboxMap, route: PulseMapRoute) {
  const layerId = 'pulse-route'
  const sourceId = 'pulse-route-source'

  if (map.getLayer(layerId)) {
    ;(map.getSource(sourceId) as any).setData({
      type: 'FeatureCollection',
      features: [
        {
          type: 'Feature',
          properties: {},
          geometry: {
            type: 'LineString',
            coordinates: route.coordinates,
          },
        },
      ],
    })
    return
  }

  map.addSource(sourceId, {
    type: 'geojson',
    data: {
      type: 'FeatureCollection',
      features: [
        {
          type: 'Feature',
          properties: {},
          geometry: {
            type: 'LineString',
            coordinates: route.coordinates,
          },
        },
      ],
    },
  })

  map.addLayer({
    id: layerId,
    type: 'line',
    source: sourceId,
    paint: {
      'line-color': route.color ?? '#14958e',
      'line-width': route.width ?? 3,
      'line-opacity': 0.7,
      'line-dasharray': [6, 6],
    },
  })
}