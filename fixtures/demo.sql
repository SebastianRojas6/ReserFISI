-- Solo para desarrollo. No crea cuentas ni contraseñas.
-- Desde la interfaz, pide una contraseña temporal con el código de cada estudiante.
INSERT INTO student_roster (student_code, full_name, email) VALUES
    ('20260001', 'Lucía Torres', 'lucia.torres@fisi.example'),
    ('20260002', 'Mateo Rojas', 'mateo.rojas@fisi.example')
ON CONFLICT DO NOTHING;
