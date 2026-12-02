-- 0027: create delivery orders with real, optionally selected coordinates.
--
-- Location rows and the order are written in one transaction. Coordinates are
-- accepted only as user-selected/provider-returned input; they are never derived
-- from the address text.

create or replace function public.create_delivery_order_with_locations(
  p_business_id uuid,
  p_customer_name text,
  p_customer_phone text,
  p_pickup_text text,
  p_destination_text text,
  p_pickup_latitude numeric default null,
  p_pickup_longitude numeric default null,
  p_destination_latitude numeric default null,
  p_destination_longitude numeric default null,
  p_description text default null,
  p_parcel_details jsonb default '{}'::jsonb,
  p_service_type text default 'delivery',
  p_price_amount numeric default null,
  p_payment_method public.payment_method default null,
  p_scheduled_at timestamptz default null
)
returns public.orders
language plpgsql
security definer
set search_path = pg_catalog, public
as $$
declare
  v_order public.orders;
  v_pickup_location_id uuid;
  v_destination_location_id uuid;
begin
  if (p_pickup_latitude is null) <> (p_pickup_longitude is null) then
    raise exception 'pickup latitude and longitude must be provided together'
      using errcode = '22023';
  end if;
  if (p_destination_latitude is null) <> (p_destination_longitude is null) then
    raise exception 'destination latitude and longitude must be provided together'
      using errcode = '22023';
  end if;
  if p_pickup_latitude is not null and (
    p_pickup_latitude not between -90 and 90
    or p_pickup_longitude not between -180 and 180
  ) then
    raise exception 'pickup coordinates are outside valid latitude/longitude ranges'
      using errcode = '22023';
  end if;
  if p_destination_latitude is not null and (
    p_destination_latitude not between -90 and 90
    or p_destination_longitude not between -180 and 180
  ) then
    raise exception 'destination coordinates are outside valid latitude/longitude ranges'
      using errcode = '22023';
  end if;

  v_order := public.create_delivery_order(
    p_business_id,
    p_customer_name,
    p_customer_phone,
    p_pickup_text,
    p_destination_text,
    p_description,
    p_parcel_details,
    p_service_type,
    p_price_amount,
    p_payment_method,
    p_scheduled_at
  );

  insert into public.locations (
    business_id, label, address_line, lat, lng
  ) values (
    p_business_id,
    left(btrim(p_pickup_text), 120),
    btrim(p_pickup_text),
    p_pickup_latitude,
    p_pickup_longitude
  ) returning id into v_pickup_location_id;

  insert into public.locations (
    business_id, label, address_line, lat, lng
  ) values (
    p_business_id,
    left(btrim(p_destination_text), 120),
    btrim(p_destination_text),
    p_destination_latitude,
    p_destination_longitude
  ) returning id into v_destination_location_id;

  update public.orders
     set pickup_location_id = v_pickup_location_id,
         destination_location_id = v_destination_location_id
   where id = v_order.id
   returning * into v_order;

  return v_order;
end;
$$;

revoke all on function public.create_delivery_order_with_locations(
  uuid, text, text, text, text, numeric, numeric, numeric, numeric,
  text, jsonb, text, numeric, public.payment_method, timestamptz
) from public, anon;
grant execute on function public.create_delivery_order_with_locations(
  uuid, text, text, text, text, numeric, numeric, numeric, numeric,
  text, jsonb, text, numeric, public.payment_method, timestamptz
) to authenticated;
