-- KALPBOAT - data awal. Jalankan SETELAH schema.sql. Aman dijalankan ulang.

insert into public.components (slug,name,category,geometry_type,default_params,description) values
('sphere','Bola','umum','sphere','{"radius": 0.5}'::jsonb,'Benda bulat, mis. bola pada gerak parabola'),
('box','Balok','umum','box','{"width": 1, "height": 1, "depth": 1}'::jsonb,'Balok atau kubus'),
('cylinder','Silinder','umum','cylinder','{"radius": 0.5, "height": 1}'::jsonb,'Silinder atau tiang'),
('cone','Kerucut','matematika','cone','{"radius": 0.5, "height": 1}'::jsonb,'Kerucut'),
('inclined-plane','Bidang Miring','fisika','wedge','{"length": 4, "angle_deg": 30, "width": 1}'::jsonb,'Bidang miring'),
('vector-arrow','Panah Vektor','matematika','arrow','{"dx": 1, "dy": 0, "dz": 0, "magnitude": 1}'::jsonb,'Panah gaya, kecepatan, atau vektor'),
('trajectory-line','Garis Lintasan','fisika','polyline','{"points": []}'::jsonb,'Lintasan dari daftar titik [x,y,z]'),
('function-graph-3d','Grafik Fungsi 3D','matematika','function_graph','{"a": 1, "b": 0, "c": 0, "x_min": -5, "x_max": 5}'::jsonb,'Grafik y = ax^2 + bx + c'),
('grid-floor','Lantai Grid','umum','grid','{"size": 20, "divisions": 20}'::jsonb,'Lantai acuan'),
('spring','Pegas','fisika','helix','{"length": 2, "coils": 10, "stiffness_n_per_m": 100}'::jsonb,'Pegas'),
('pulley','Katrol','fisika','torus','{"radius": 0.5}'::jsonb,'Katrol'),
('rope','Tali','fisika','tube','{"length": 2, "radius": 0.03}'::jsonb,'Tali atau kabel'),
('atom','Atom','kimia','sphere','{"radius": 0.4, "element": "C"}'::jsonb,'Satu atom'),
('chemical-bond','Ikatan Kimia','kimia','cylinder','{"radius": 0.08, "length": 1, "order": 1}'::jsonb,'Ikatan antar atom'),
('point-marker','Titik Penanda','matematika','point','{"radius": 0.08}'::jsonb,'Penanda koordinat')
on conflict (slug) do update set name=excluded.name, category=excluded.category, geometry_type=excluded.geometry_type, default_params=excluded.default_params, description=excluded.description;

-- Angka material = perkiraan untuk visualisasi demo, BUKAN data uji laboratorium.
insert into public.materials (slug,name,is_local_indonesia,properties,color_hex) values
('steel','Baja',false,'{"density_kg_m3": 7850, "youngs_modulus_gpa": 200, "is_estimate": true}'::jsonb,'#8A8D91'),
('wood-standard','Kayu',false,'{"density_kg_m3": 600, "youngs_modulus_gpa": 11, "is_estimate": true}'::jsonb,'#A0703C'),
('concrete','Beton',false,'{"density_kg_m3": 2400, "youngs_modulus_gpa": 30, "is_estimate": true}'::jsonb,'#B5B5AD'),
('rubber','Karet',false,'{"density_kg_m3": 1100, "youngs_modulus_gpa": 0.05, "is_estimate": true}'::jsonb,'#2F2F2F'),
('engineered-bamboo','Bambu Rekayasa',true,'{"density_kg_m3": 700, "youngs_modulus_gpa": 17, "is_estimate": true}'::jsonb,'#C9B458'),
('coconut-fiber','Sabut Kelapa (Komposit)',true,'{"density_kg_m3": 900, "youngs_modulus_gpa": 4, "is_estimate": true}'::jsonb,'#8B5A2B'),
('rice-husk-silica','Silika Sekam Padi',true,'{"density_kg_m3": 2000, "youngs_modulus_gpa": 70, "is_estimate": true}'::jsonb,'#D9D4C5'),
('seaweed-biocomposite','Biokomposit Rumput Laut',true,'{"density_kg_m3": 1200, "youngs_modulus_gpa": 2, "is_estimate": true}'::jsonb,'#3F7F5F')
on conflict (slug) do update set name=excluded.name, is_local_indonesia=excluded.is_local_indonesia, properties=excluded.properties, color_hex=excluded.color_hex;
