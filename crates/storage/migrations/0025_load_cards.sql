-- A card can also be for a problem of the load generator, which its log told. Its path is empty.
ALTER TABLE incident_cards
    DROP CONSTRAINT incident_cards_signal_check,
    ADD CONSTRAINT incident_cards_signal_check CHECK (signal IN (
        'errors', 'sla', 'latency', 'throughput', 'out_of_memory', 'out_of_ports', 'lost_remote'
    ));
