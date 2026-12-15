-- Upstream ErsatzTV 048be561 (Update_FFmpegProfileAllowBFrames) restores
-- Allow B-Frames enabled by default and enables it on every existing profile.
-- Operators uncheck it for decoders that cannot handle B-frames.
UPDATE "FFmpegProfile" SET "AllowBFrames" = 1;
