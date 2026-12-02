import unittest
from types import SimpleNamespace

from pulse_service.api import ALLOWED_RPC, _rpc


class FakeDatabase:
    def __init__(self):
        self.calls = []

    def rpc(self, name, body, token):
        self.calls.append((name, body, token))
        return {"id": "created"}


def request(db, name, body):
    return SimpleNamespace(
        params={"name": name},
        body=body,
        need_token=lambda: "user-token",
        db=lambda: db,
    )


class RpcAllowlistTests(unittest.TestCase):
    def test_create_order_with_locations_is_allowlisted_and_forwards_user_token(self):
        db = FakeDatabase()
        body = {
            "p_business_id": "workspace",
            "p_pickup_latitude": 6.5,
            "p_pickup_longitude": 3.4,
        }

        status, response = _rpc(
            request(db, "create_delivery_order_with_locations", body)
        )

        self.assertEqual(status, 201)
        self.assertEqual(response, {"id": "created"})
        self.assertEqual(
            db.calls,
            [("create_delivery_order_with_locations", body, "user-token")],
        )

    def test_legacy_unimplemented_create_order_alias_is_not_exposed(self):
        self.assertNotIn("create_order", ALLOWED_RPC)

    def test_mark_notification_read_is_allowlisted_and_forwards_user_token(self):
        db = FakeDatabase()
        body = {"p_notification_id": "notification-id"}

        status, response = _rpc(request(db, "mark_notification_read", body))

        self.assertEqual(status, 201)
        self.assertEqual(response, {"id": "created"})
        self.assertEqual(
            db.calls,
            [("mark_notification_read", body, "user-token")],
        )


if __name__ == "__main__":
    unittest.main()
