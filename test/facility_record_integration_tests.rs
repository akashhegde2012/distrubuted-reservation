#[path = "../src/message.rs"]
mod message;

use message::{Booking, Day, FacilityRecord, Update};

fn make_booking(facility: &mut FacilityRecord, booking: &Booking) -> bool {
    facility.is_slot_availaible(booking.day, booking.start_slot, booking.num_slots, booking.user_id)
}

#[test]
fn facility_record_serialization_roundtrip_after_bookings() {
    let mut record = FacilityRecord::new();

    let booking_a = Booking {
        facility_name: "facility1".to_string(),
        day: Day::Monday,
        start_slot: 2,
        num_slots: 2,
        user_id: 10,
    };
    let booking_b = Booking {
        facility_name: "facility1".to_string(),
        day: Day::Thursday,
        start_slot: 6,
        num_slots: 3,
        user_id: 11,
    };

    assert!(make_booking(&mut record, &booking_a));
    assert!(make_booking(&mut record, &booking_b));

    let mut buffer = Vec::new();
    record.serialize(&mut buffer);

    let mut pos = 0;
    let decoded = FacilityRecord::deserialize(&buffer, &mut pos);

    assert_eq!(record, decoded);
    assert_eq!(pos, buffer.len());
}

#[test]
fn facility_update_shifts_booking_without_overlap() {
    let mut record = FacilityRecord::new();

    let base_booking = Booking {
        facility_name: "facility1".to_string(),
        day: Day::Tuesday,
        start_slot: 4,
        num_slots: 4,
        user_id: 3,
    };

    assert!(make_booking(&mut record, &base_booking));

    let mut conflicting_booking = base_booking.clone();
    conflicting_booking.start_slot = 10;
    conflicting_booking.user_id = 5;
    assert!(make_booking(&mut record, &conflicting_booking));

    let update = Update {
        confirmation_id: 1,
        offset: 2,
    };

    assert!(record.update_booking(
        base_booking.day,
        base_booking.start_slot,
        base_booking.num_slots,
        base_booking.user_id,
        update.offset
    ));

    let start = base_booking.start_slot as usize;
    let new_start = (base_booking.start_slot as i16 + update.offset as i16) as usize;
    let end = start + base_booking.num_slots as usize;
    let new_end = new_start + base_booking.num_slots as usize;

    let day_view = &record[Day::Tuesday];
    if update.offset > 0 {
        assert!(day_view[start..new_start].iter().all(|slot| *slot == 0));
    } else {
        assert!(day_view[new_end..end].iter().all(|slot| *slot == 0));
    }

    assert!(day_view[new_start..new_end]
        .iter()
        .all(|slot| *slot == base_booking.user_id));

    let conflict_start = conflicting_booking.start_slot as usize;
    let conflict_end = conflict_start + conflicting_booking.num_slots as usize;
    assert!(day_view[conflict_start..conflict_end]
        .iter()
        .all(|slot| *slot == conflicting_booking.user_id));
}
