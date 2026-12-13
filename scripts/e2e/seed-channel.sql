-- Only for disposable hosts. Exercise the actual startup profile, and fail if
-- channel 1 was already created by the server or the profile is missing.
INSERT INTO "Channel" (
    "Id", "UniqueId", "Number", "SortNumber", "Name", "FFmpegProfileId",
    "StreamingEngine", "StreamingMode", "StreamSelectorMode", "SubtitleMode",
    "MusicVideoCreditsMode", "SongVideoMode", "PlayoutSource", "PlayoutMode",
    "TranscodeMode", "IdleBehavior", "IsEnabled", "ShowInEpg"
) VALUES (
    1, '00000000-0000-4000-8000-000000000001', :number, CAST(:number AS REAL),
    'ErsatzRS', (SELECT "Value" FROM "ConfigElement" WHERE "Key" = 'ffmpeg.default_profile_id'),
    1, 5, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1
);
