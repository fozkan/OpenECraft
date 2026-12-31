//! The status bar: position of the cursor (and typed coordinates), grid, layer, zoom,
//! the hint of the tool, the work area, the language, the lock of the page, the state
//! of the servers and the messages of the session. Segments open what they show.

use crate::commands::Cmd;

/// The tools of the panel layout whose tooltip says what they expect.
pub const LAYOUT_TOOLS: [Cmd; 26] = [
    Cmd::LayoutPlotBoundary,
    Cmd::LayoutReferencePoint,
    Cmd::LayoutMeasure,
    Cmd::LayoutSelect,
    Cmd::LayoutRail,
    Cmd::LayoutDuct,
    Cmd::LayoutBusbar,
    Cmd::LayoutCutout,
    Cmd::LayoutPlatePlane,
    Cmd::LayoutPartition,
    Cmd::LayoutBarrier,
    Cmd::LayoutSwingFrame,
    Cmd::LayoutRoutingPath,
    Cmd::LayoutReservation,
    Cmd::LayoutRouteByHand,
    Cmd::LayoutFollowRoute,
    Cmd::LayoutDrawWalls,
    Cmd::LayoutInnerWalls,
    Cmd::LayoutRoomDoor,
    Cmd::LayoutRoomWindow,
    Cmd::LayoutRoomPenetration,
    Cmd::LayoutRoomEntry,
    Cmd::LayoutPipeRun,
    Cmd::LayoutDimHorizontal,
    Cmd::LayoutDimVertical,
    Cmd::LayoutDimAligned,
];
