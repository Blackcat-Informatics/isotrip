// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The identities of the mappings that the tests of this crate prepare. None of
//! them reads a list from text, so none depends on a table definition.

use super::{Result, blanks, losses, prepared, supplied, views};
use std::{cell::RefCell, collections::BTreeSet};

thread_local! {
    static MADE: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// Keep the identity of a plan that this thread prepared.
pub(crate) fn note(identity: [u8; 32]) {
    MADE.with_borrow_mut(|made| made.insert(isotrip_wire::Hex(&identity).to_string()));
}

/// A plan that states no table definition has the identity that it has where no
/// plan can state one. The mappings are those of the tests in each `MAPPED`.
#[test]
fn a_mapping_that_reads_no_list_from_text_keeps_its_identity() -> Result<()> {
    let suites = [
        super::MAPPED,
        blanks::MAPPED,
        losses::MAPPED,
        prepared::MAPPED,
        supplied::MAPPED,
        views::MAPPED,
    ];
    for test in suites.into_iter().flatten() {
        test()?;
    }
    MADE.with_borrow(|made| {
        let absent: Vec<_> = RECORDED.iter().filter(|i| !made.contains(**i)).collect();
        assert!(
            absent.is_empty(),
            "no mapping has the identities {absent:?}"
        );
    });
    Ok(())
}

const RECORDED: [&str; 76] = [
    "000de558b2bb5341fee174dcd6550de21cb284981b81e5e4efc2c6794bc5e96c",
    "049b0ef4ca168cb193c9dde6d9c16c3308b284469858f15992c1e3106cae0a6f",
    "0defb18044657ef56bf569197befc1df5e36f6c7f577f6629d66dc1c4ec261a7",
    "133e0ab8594f11afdea1cc0006007b3db8fa2395b8f1b82fb27c862696290d4d",
    "13f637ae94ad7333d6622de1cc6e296d3111a4046b438a960a0ce957371fa791",
    "17c7394c6f024cb3dd7ae1302249db33589803d023ba4a78812f3def47538002",
    "185b7577ad70e47500de11c931ce04de5bd70d90698d41a7bdf9be31792061ea",
    "1ee7380b909716c63c820d8b0ac2fa678db74bdfd7f1a9ce46678861b090bef3",
    "1efbe0d2a4f963086a2939b11e2c21bf59fb2060e8756303e926760ffff46338",
    "1f2ddeca6be487975e029ffdac6043be5c98036e6d816f7a5d3c2fbd1aa1ef87",
    "2132c9ae80ec8df6da7aaff6393dcfe66f88c309793b6693738c6edbed326c0a",
    "21c35c9ab0a72f78dff7e6bf9b29242c36cfcf7599cf9c040296101970472001",
    "2227a8545621ad8a8a714482928e310946e5674aa7268765174ab8cce7ea4cf1",
    "2266d6ee4d4f41bc49311a998ec2582876b735f05ec1f891a10abfc93d434105",
    "2543511a2298caf01ba910ec883d03e117af98f94a1e76fcaa920fb5fd10e101",
    "25bb4d4586199e7d6c54f6379a5483339129ceb8d43df79c5e0af5a1942090f5",
    "273f7a59dc81c7a2d9c31eaf9f9d201c2f165b853995f94c502e9ab771b240f1",
    "29ce98e2b6b03aabbf29df00413c3701df8c4715e817960d1c24fb8f2bbaa8b2",
    "2c92cb7b413c88ec46752c193b4e0b9261da13fc64690e8ece9a9008a071fd99",
    "30a651c7e609728958b25f674026b815827a129053ce60d4db0e5be73d25ddb0",
    "3603ebf6aa16f0528a7146e9f841b3a7d7f975ed64199e459c1cafb77229d042",
    "3e2e2fa2bceb6f9a30d6bf43775a9c1c517256ed23c743ecfce764b83293ed99",
    "40ad7a43adca24951542050906b72fd3f5ba945a0ae505ad292ae5d36d0da100",
    "49ea685b4b378902afbeadca30281479e105c66f12a0483582e6a22384b9de9c",
    "52f539deebe6819c0e3e851d3a82e8a538afef7025b8359e93ce62da79ac8040",
    "5693d1b14a6a3beceeca7af1941abb77bdef68c3252a3d1fea18862756aa7a29",
    "569b5d8a71db687ed3cffce72c2a33c435dcda6e12242251aa3962e38bcd6739",
    "58cae164e203919e2dc5ad6965854121b353ca57b3e3526392aacf3c2bd7bf9b",
    "5cf22f762c77c90eb36813b1909270bc8a968f3153f8a382bf2aff72071b6607",
    "5e358260520e9826158b617a77f71a7432878a32c5ba1d5d3dc3f1e45ccba571",
    "60f8190721bb62bf12fe82be3be46eaa7876963136a024ad3bb8056f595a21a8",
    "621ec2a88f8ddf6373134cfac619d6be6da2c96e56b270fbb4428bf6f1e71f32",
    "6300a80f1c11eed42548874548320de227b3350d23b4164da4fed128a879b133",
    "6e57c0ca505ae0842211c9e3da83375274fdbc2c3fe56c9193d73dea37bd2c50",
    "71c74873a60a6bee7f10862acd8aad69a22c16f45254f9330d228501e9e55e32",
    "753c020956a1e8589814692129ea9be14a51cc3e43a7cd173684440709a0862b",
    "789858ec93befe94168f626b2bc9daf56300114e43ac9f7a26a3e0136def9cf6",
    "794405534f29223c55daa82e5a4d4eba478b9f2bfd0413daefad54e6f25b3aa1",
    "7ab93dae90db1b4c088474ec9cd1f120b7f24087cb781cca80828b51c831888b",
    "7add69036a15a791f50a88dba73fcc31e5bdf13c884fd0634a0e659c72440af3",
    "7e315129a8905f824ef97605d12d3d66c2b1eff1b15a9dac9bcb63da5ff23a49",
    "8231d13f32a5bd1764c0dad0825afd09d450e56c4334bbb62a5c6d5393bdb7a5",
    "83b8e1a7a5195b3cc2e6ec8c3f25452af97b85f4dffd58c5c005c497be619d56",
    "8a93d181458b6c152ec3b933a911297be907cbd5b2e8c95c58c7b808be0ebde9",
    "9037c572858f4c23032b73e4a30f0b9e35e7022d1961b2b5a38d6b0d55ab3441",
    "a07032c365a9f1c8774cea4ac5f750926cc5db4a23e5dd723cdea97a43b5c5c9",
    "a6868a8b68054883c2e758f846103726ce12aab51b29e736717635f4f507bf10",
    "a800273d75058702107e8a89b059328c6343fed1801efcaa43ca02ba3a49665f",
    "af6c406f44bf15a4db2686adc32c0bd92eb2538194bc5ec23410ac84a494c3ba",
    "bb7fa50c2b62f0297f98e78a516302ccf58c670b9edf6e6a9da5b24a2a1c5669",
    "bf9673c302c842d3941fb584f53cb5028358c672311ff9ed001132c2274b11a5",
    "c8578f285d086312e614cb028f14ddeebc7a3a30bae64cc51f90743a020412d0",
    "cb219fc72753da9b0f50231b6c6b1e84d728da0f3d671d52c502c4d8a489a909",
    "cd2590755df504ecbf92e5f2b5974e383e05589e5dbaf0a367a2064ce793dbad",
    "d073cc1d3dcd0ddee66d19ebdc086b1645991c19fae6ab6c376e8704869ed42e",
    "d2673029588584745ada103d1e6317224859e6e7e10bc7eb4e5b36b60273189d",
    "d36fd072832a13dbf1c0206c88fafaa4b00320b32fcb1df038d4a4f0dba5826f",
    "d573791190b836cdf5b11277bd89272f08d540c49745106ed063042135ed8bab",
    "d5e7774634f89ddc2517ead97c4338d28472757c3b0245d74e1cf19f9b0c7d51",
    "d9cb540c186bab33e6810c9c90da1ba1ebea5c215012017b61c7decbea5749e3",
    "dbae191c35045d15ab7bce3f817976cadbfd4461874fa83d6d982772a3fe3c79",
    "dcb09c5409cf1d02c936d2a0e1f91b25ad9a109a15d4a0d93b691ca0d13a6f8c",
    "de11fb50d2e910c6238abee2573189e896049b64ce6b85cc284d0ebaf6bf5f1a",
    "e04c86ec7d8def9867708e0795250b6650375314dcd3384cf57fb2f9de53d2dc",
    "e0d01e6f043445bb2a02e1743102af76369ae4030f703fe757479e1e2e06c445",
    "e2e358e9c8f167f9db4288ea653645187c97f5574c0c14da1a95ca33d400ae60",
    "e44e7fca629e299702dab649a180ad143bc05165d6dd9c354edcecdb44a08ce7",
    "eb4c24403f7bebdeb74e10d378466aae15996ab318552ec383e20f4c6c0e5465",
    "f09561ef352b20ea032971671a3b7429a92168423c57028a13be94b2cd75d981",
    "f3cd82370abab775c3db9af91f7349f72b674e299f14ab03435e58b6a7de01c4",
    "f659d54fbd383121314b3f9679f36cc0cdb7167a62ebac8990742d4f05b107b5",
    "fc08a477ee6ea4f8954957dd4e4b148b5d54fcf53dd90042c30a5ccaddbe0b97",
    "fe12127d406f79a6aeeff4e7bc8b78524e505db127d9cf46943c9a0b8e44fcc9",
    "fe24126ace3604752d8145bf4e37b6b69c666f20ab328fa828defcab785c9915",
    "fe7d7c90076294fbab3290ccd49ecf882e09e9f8a3140ecc313a8b373e4abfc5",
    "ffbddcf396d8d47fb9d61ec22812c96de19846bacc277af062a223f65c0cd80a",
];
