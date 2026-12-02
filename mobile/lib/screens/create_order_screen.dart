import 'package:flutter/material.dart';

import '../data/models.dart';
import '../data/pulse_data.dart';
import '../maps/map_config.dart';
import 'location_selection_screen.dart';

class CreateOrderScreen extends StatefulWidget {
  const CreateOrderScreen({
    super.key,
    required this.data,
    required this.businessId,
  });

  final PulseData data;
  final String businessId;

  @override
  State<CreateOrderScreen> createState() => _CreateOrderScreenState();
}

class _CreateOrderScreenState extends State<CreateOrderScreen> {
  final _formKey = GlobalKey<FormState>();
  final _customer = TextEditingController();
  final _phone = TextEditingController();
  final _pickup = TextEditingController();
  final _destination = TextEditingController();
  final _description = TextEditingController();
  final _price = TextEditingController();
  LatLng? _pickupPoint;
  LatLng? _destinationPoint;
  String _serviceType = 'delivery';
  bool _saving = false;
  String? _error;
  OrderRow? _created;

  @override
  void dispose() {
    _customer.dispose();
    _phone.dispose();
    _pickup.dispose();
    _destination.dispose();
    _description.dispose();
    _price.dispose();
    super.dispose();
  }

  Future<void> _selectLocation({required bool isPickup}) async {
    final controller = isPickup ? _pickup : _destination;
    final point = isPickup ? _pickupPoint : _destinationPoint;
    final result = await Navigator.of(context).push<LocationSelectionResult>(
      MaterialPageRoute(
        builder: (_) => LocationSelectionScreen(
          title: isPickup ? 'Pickup location' : 'Destination location',
          initialPoint: point ?? kLagosCenter,
          isPickup: isPickup,
        ),
      ),
    );
    if (result == null || !mounted) return;
    setState(() {
      controller.text = result.label ?? controller.text;
      final selected = LatLng(result.latitude, result.longitude);
      if (isPickup) {
        _pickupPoint = selected;
      } else {
        _destinationPoint = selected;
      }
    });
  }

  Future<void> _create() async {
    if (!_formKey.currentState!.validate()) return;
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      final order = await widget.data.createDeliveryOrder(
        businessId: widget.businessId,
        customerName: _customer.text,
        customerPhone: _phone.text,
        pickupText: _pickup.text,
        destinationText: _destination.text,
        pickupLatitude: _pickupPoint?.latitude,
        pickupLongitude: _pickupPoint?.longitude,
        destinationLatitude: _destinationPoint?.latitude,
        destinationLongitude: _destinationPoint?.longitude,
        description: _description.text,
        serviceType: _serviceType,
        priceAmount: _price.text.trim().isEmpty
            ? null
            : double.parse(_price.text.trim()),
      );
      if (mounted) setState(() => _created = order);
    } on PulseApiError catch (error) {
      if (mounted) setState(() => _error = error.message);
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final created = _created;
    return Scaffold(
      appBar: AppBar(title: const Text('Create order')),
      body: created == null ? _form() : _success(created),
    );
  }

  Widget _form() => Form(
    key: _formKey,
    child: ListView(
      padding: const EdgeInsets.all(20),
      children: [
        if (_error != null) ...[
          Text(_error!, style: const TextStyle(color: Colors.red)),
          const SizedBox(height: 12),
        ],
        TextFormField(
          controller: _customer,
          decoration: const InputDecoration(labelText: 'Customer name'),
          validator: (value) => (value ?? '').trim().length > 1
              ? null
              : 'Enter the customer name.',
        ),
        const SizedBox(height: 12),
        TextFormField(
          controller: _phone,
          keyboardType: TextInputType.phone,
          decoration: const InputDecoration(
            labelText: 'Customer phone',
            hintText: '+2348012345678',
          ),
          validator: (value) =>
              RegExp(r'^\+[1-9][0-9]{6,14}$').hasMatch((value ?? '').trim())
              ? null
              : 'Enter the phone in international E.164 format.',
        ),
        const SizedBox(height: 12),
        TextFormField(
          controller: _pickup,
          decoration: const InputDecoration(labelText: 'Pickup address'),
          validator: _requiredAddress,
        ),
        Align(
          alignment: Alignment.centerLeft,
          child: TextButton.icon(
            onPressed: () => _selectLocation(isPickup: true),
            icon: const Icon(Icons.location_on_outlined),
            label: Text(
              _pickupPoint == null ? 'Choose pickup on map' : 'Move pickup pin',
            ),
          ),
        ),
        TextFormField(
          controller: _destination,
          decoration: const InputDecoration(labelText: 'Destination address'),
          validator: _requiredAddress,
        ),
        Align(
          alignment: Alignment.centerLeft,
          child: TextButton.icon(
            onPressed: () => _selectLocation(isPickup: false),
            icon: const Icon(Icons.flag_outlined),
            label: Text(
              _destinationPoint == null
                  ? 'Choose destination on map'
                  : 'Move destination pin',
            ),
          ),
        ),
        DropdownButtonFormField<String>(
          initialValue: _serviceType,
          decoration: const InputDecoration(labelText: 'Service'),
          items: const [
            DropdownMenuItem(value: 'delivery', child: Text('Delivery')),
            DropdownMenuItem(value: 'moving', child: Text('Moving')),
            DropdownMenuItem(value: 'errand', child: Text('Errand')),
            DropdownMenuItem(value: 'freight', child: Text('Freight')),
          ],
          onChanged: (value) {
            if (value != null) setState(() => _serviceType = value);
          },
        ),
        const SizedBox(height: 12),
        TextFormField(
          controller: _description,
          maxLines: 3,
          decoration: const InputDecoration(labelText: 'Description (optional)'),
        ),
        const SizedBox(height: 12),
        TextFormField(
          controller: _price,
          keyboardType: const TextInputType.numberWithOptions(decimal: true),
          decoration: const InputDecoration(labelText: 'Price (optional)'),
          validator: (value) {
            if ((value ?? '').trim().isEmpty) return null;
            final price = double.tryParse(value!.trim());
            return price != null && price.isFinite && price >= 0
                ? null
                : 'Enter a valid non-negative price.';
          },
        ),
        const SizedBox(height: 24),
        FilledButton.icon(
          onPressed: _saving ? null : _create,
          icon: _saving
              ? const SizedBox(
                  width: 18,
                  height: 18,
                  child: CircularProgressIndicator(strokeWidth: 2),
                )
              : const Icon(Icons.add),
          label: Text(_saving ? 'Creating…' : 'Create order'),
        ),
      ],
    ),
  );

  String? _requiredAddress(String? value) =>
      (value ?? '').trim().length >= 3 ? null : 'Enter an address or landmark.';

  Widget _success(OrderRow order) => Center(
    child: Padding(
      padding: const EdgeInsets.all(24),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          const Icon(Icons.check_circle_outline, size: 48),
          const SizedBox(height: 12),
          Text('Order ${order.reference} created'),
          const SizedBox(height: 6),
          const Text(
            'The shipment and its first tracking event were created by the database.',
            textAlign: TextAlign.center,
          ),
          const SizedBox(height: 20),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Back to workspace'),
          ),
        ],
      ),
    ),
  );
}
