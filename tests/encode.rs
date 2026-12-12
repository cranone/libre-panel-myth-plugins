#[cfg(test)]
mod encoding_tests {
    use super::*;
    #[test]
    fn compare_cli() {
        for (profile,w,h) in [(Profile::MCVKA08,320,240),(Profile::MCVKC03,960,360)] {
            let mut rgb=Vec::new();
            for y in 0..h { for x in 0..w {rgb.extend(pattern_pixel(x,y,w,h).map(|n| n as u8));}}
            let reference=test_frame(profile,false);
            assert_eq!(encode(profile,&rgb,100),&reference[8..reference.len()-8]);
            assert!(encode(profile,&rgb,0).chunks_exact(4).all(|p|p==[128,16,128,16]));
        }
        assert!(parse_serial(&[0x5a,0xa5,29,1]).is_err());
    }
}
