#[path = "../src/message.rs"]
mod message;

use message::{Booking, Day, FacilityRecord, Monitor, QueryRequest};

#[test]
fn booking_roundtrip_serialization() {
    let booking = Booking {
        facility_name: "facility1".to_string(),
        day: Day::Wednesday,
        start_slot: 4,
        num_slots: 3,
        user_id: 42,
    };

    let mut buffer = Vec::new();
    booking.serialize(&mut buffer);

    let mut pos = 0;
    let decoded = Booking::deserialize(&buffer, &mut pos);

    assert_eq!(booking, decoded);
    assert_eq!(pos, buffer.len());
}

#[test]
fn facility_record_prevents_overlapping_bookings() {
    let mut record = FacilityRecord::new();

    assert!(record.is_slot_availaible(Day::Monday, 0, 4, 7));

    assert!(!record.is_slot_availaible(Day::Monday, 1, 2, 8));

    assert!(record.is_slot_availaible(Day::Tuesday, 6, 2, 9));
    assert!(!record.is_slot_availaible(Day::Tuesday, 14, 4, 1));
}

#[test]
fn query_request_roundtrip() {
    let request = QueryRequest {
        name: "facility2".to_string(),
        days: vec![Day::Monday, Day::Friday],
    };

    let mut buffer = Vec::new();
    request.serialize(&mut buffer);

    let mut pos = 0;
    let decoded = QueryRequest::deserialize(&buffer, &mut pos);

    assert_eq!(request.name, decoded.name);
    assert_eq!(request.days, decoded.days);
}

#[test]
fn monitor_roundtrip_serialization() {
    let monitor = Monitor { duration: 1_200 };

    let mut buffer = Vec::new();
    monitor.serialize(&mut buffer);

    let mut pos = 0;
    let decoded = Monitor::deserialize(&buffer, &mut pos);

    assert_eq!(monitor.duration, decoded.duration);
    assert_eq!(pos, buffer.len());
}
