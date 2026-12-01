import 'package:flutter_test/flutter_test.dart';
import 'package:pulse_mobile/maps/map_config.dart';

void main() {
  group('LatLng distance', () {
    test('returns zero for the same point', () {
      expect(const LatLng(6.5244, 3.3792).distanceTo(kLagosCenter), 0);
    });

    test('uses the haversine distance in kilometres', () {
      expect(
        const LatLng(0, 0).distanceTo(const LatLng(0, 1)),
        closeTo(111.195, 0.01),
      );
    });

    test('remains stable for antipodal points', () {
      expect(
        const LatLng(0, 0).distanceTo(const LatLng(0, 180)),
        closeTo(20015.1, 0.1),
      );
    });
  });

  test('provides a map style in debug builds', () {
    expect(pulseMapStyleUrl(), isNotEmpty);
  });
}
