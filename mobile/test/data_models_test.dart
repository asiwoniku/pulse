import 'package:flutter_test/flutter_test.dart';
import 'package:pulse_mobile/data/models.dart';

void main() {
  test('order OTP requirement reads the database column name', () {
    final order = OrderRow.fromJson(<String, dynamic>{
      'id': 'order-1',
      'reference': 'ORD-2026-00001',
      'status': 'assigned',
      'delivery_otp_required': true,
    });

    expect(order.requiresOtp, isTrue);
  });

  test('driver assignment reads nested order OTP requirement', () {
    final assignment = Assignment.fromJson(<String, dynamic>{
      'id': 'assignment-1',
      'order_id': 'order-1',
      'status': 'pending',
      'order': <String, dynamic>{
        'reference': 'ORD-2026-00001',
        'delivery_otp_required': true,
      },
    });

    expect(assignment.orderReference, 'ORD-2026-00001');
    expect(assignment.requiresOtp, isTrue);
  });

  test('shipment event preserves validated map coordinates', () {
    final event = ShipmentEvent.fromJson(<String, dynamic>{
      'event_id': 'event-1',
      'event_type': 'IN_TRANSIT',
      'source_type': 'pulse',
      'verification_status': 'verified',
      'latitude': 6.5244,
      'longitude': 3.3792,
    });

    expect(event.latitude, 6.5244);
    expect(event.longitude, 3.3792);
    expect(event.isVerified, isTrue);
  });
}
