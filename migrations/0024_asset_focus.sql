-- Focal point of an image, as fractions of its width and height: {"x":0.5,"y":0.3}.
-- NULL means the centre. Framing is applied by the site: files are never rewritten.
ALTER TABLE assets ADD COLUMN focus jsonb;
