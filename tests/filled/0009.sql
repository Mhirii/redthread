UPDATE campaigns SET slas = '{"default": {"average": 1000, "percentiles": {"90": 2000}, "error_rate": 10000}, "overrides": {}}', slas_confirmed = true
    WHERE id = '00000000-0000-4000-8000-000000000041';
UPDATE campaigns SET slas = (SELECT slas FROM campaigns WHERE slas_confirmed), slas_from = '00000000-0000-4000-8000-000000000041'
    WHERE id = '00000000-0000-4000-8000-000000000042';
