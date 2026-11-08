-- Pairing requests from the local network (SRV-039). A device that found the server with mDNS asks to
-- pair, and the request waits in an admin queue. It is an ordinary device code underneath, so
-- approving it finishes pairing the same way, and the device polls for its tokens as usual.
--
-- `origin` is 'code' for a code someone types in, and 'lan' for a request in the admin queue.
-- `request_id` names a queued request to admins without giving away the device's secret. `model` and
-- `requester_address` are facts the admin compares with the device in front of them. `requester_group` is
-- that address as limits count it (SRV-262: an IPv6 address counts as its /64).
ALTER TABLE device_codes ADD COLUMN origin TEXT NOT NULL DEFAULT 'code';
ALTER TABLE device_codes ADD COLUMN request_id TEXT;
ALTER TABLE device_codes ADD COLUMN model TEXT;
ALTER TABLE device_codes ADD COLUMN requester_address TEXT;
ALTER TABLE device_codes ADD COLUMN requester_group TEXT;
CREATE UNIQUE INDEX device_codes_request_idx ON device_codes (request_id);
CREATE INDEX device_codes_queue_idx ON device_codes (origin, state, requester_group);
